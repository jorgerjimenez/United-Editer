//! United Editer: raw layers rendered by LightCraft's develop pipeline (phase 2, decision D2).
//!
//! PhotoCraft's document holds a [`RawLayer`] (the original's path plus LightCraft develop
//! settings). This crate is the bridge that turns one into pixels: it keeps a private, in-memory
//! LightCraft session and renders through the same call LightCraft's own export uses, so a raw
//! layer looks exactly as LightCraft would export it.
//!
//! The hand-over format is 16-bit ProPhoto RGB, the same encoding PhotoCraft already uses for
//! raws it develops itself (ROMM primaries, D50, gamma 1.8 in both apps). It is an interim
//! choice: decision D6's scene-linear float working space replaces it when the compositor moves
//! to that space (risk R3), and only this crate changes then.
//!
//! The renderer never writes next to an original: LightCraft's XMP auto-write is forced off and
//! its catalog lives in memory only.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use lightcraft_engine::Session;
use lightcraft_engine::catalog::PhotoId;
use lightcraft_pipeline::{DeepSamples, OutputDepth, OutputSpace};
use photocraft_doc::{ColorMode, Document, Layer, LayerContent, PixelFormat, RawLayer, RawSource, Rect, SampleType, Size, Surface};

pub use photocraft_doc::raw_layer::DevelopSettings;

/// The colour space of every raw layer render (see the crate docs).
pub const RENDER_SPACE: OutputSpace = OutputSpace::ProPhoto;

/// Raws larger than this on either edge are refused before anything is allocated.
const MAX_EDGE: usize = 65_535;

/// Renders raw layers. One per document window is enough; it caches decoded originals.
pub struct RawRenderer {
    session: Session,
    /// Originals already imported into the private session, by path.
    photos: HashMap<String, PhotoId>,
}

impl Default for RawRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl RawRenderer {
    /// A renderer reading originals from disk, with LightCraft's default AI denoise models (as
    /// its CLI and export use them).
    pub fn new() -> Self {
        let mut session = Session::new().with_fs().with_default_denoise_models();
        session.xmp.auto_write = false;
        Self { session, photos: HashMap::new() }
    }

    fn photo(&mut self, path: &str) -> Result<PhotoId, String> {
        if let Some(id) = self.photos.get(path) {
            return Ok(*id);
        }
        let r = self.session.execute("library.import", &serde_json::json!({ "paths": [path] })).map_err(|e| format!("{path}: {e}"))?;
        let id = r.get("imported").and_then(|v| v.get(0)).and_then(serde_json::Value::as_u64).ok_or_else(|| format!("{path}: not a readable photo"))?;
        let id = PhotoId(id);
        self.photos.insert(path.to_string(), id);
        Ok(id)
    }

    /// A raw layer for the file at `path`, starting from the settings LightCraft gives a fresh
    /// import (its defaults, or the file's own XMP when it has one). Nothing is rendered yet.
    pub fn open(&mut self, path: &str) -> Result<RawLayer, String> {
        let id = self.photo(path)?;
        let develop = self.session.catalog.photo(id).map(|p| (*p.develop).clone()).ok_or_else(|| format!("{path}: not in the catalog"))?;
        Ok(RawLayer::new(RawSource { path: path.to_string() }, develop))
    }

    /// The full-size output dimensions of `layer` (after its crop and geometry).
    pub fn output_size(&mut self, layer: &RawLayer) -> Result<(usize, usize), String> {
        let id = self.photo(&layer.source.path)?;
        let p = self.session.catalog.photo(id).ok_or("photo left the catalog")?;
        let (w, h) = lightcraft_pipeline::native_output_size(p.width.max(1) as usize, p.height.max(1) as usize, &layer.develop);
        let (w, h) = ((w.round() as usize).max(1), (h.round() as usize).max(1));
        if w > MAX_EDGE || h > MAX_EDGE {
            return Err(format!("{}: {w}×{h} is larger than a document can be", layer.source.path));
        }
        Ok((w, h))
    }

    /// Render `layer` at full size into a new 16-bit RGBA surface (ProPhoto RGB, opaque).
    pub fn render(&mut self, layer: &RawLayer) -> Result<Surface, String> {
        let (w, h) = self.output_size(layer)?;
        let id = self.photo(&layer.source.path)?;
        self.session.set_develop(id, layer.develop.clone(), "raw layer").map_err(|e| e.to_string())?;
        let r = self.session.render_export(id, w, h, RENDER_SPACE, OutputDepth::U16)?;
        let deep = r.deep.ok_or("LightCraft returned no 16-bit render")?;
        let DeepSamples::U16(rgb) = &deep.samples else { return Err("LightCraft returned float samples for a 16-bit render".into()) };
        rgb16_to_surface(deep.width, deep.height, rgb)
    }

    /// Re-render `layer`'s cache if its source or settings changed since it was made. Returns
    /// whether it rendered.
    pub fn refresh(&mut self, layer: &mut RawLayer) -> Result<bool, String> {
        let key = cache_key(layer)?;
        if layer.cache.is_some() && layer.cache_key == Some(key) {
            return Ok(false);
        }
        layer.cache = Some(self.render(layer)?);
        layer.cache_key = Some(key);
        Ok(true)
    }

    /// A new 16-bit ProPhoto document holding `layer` (rendered) as its only layer.
    pub fn document(&mut self, name: &str, mut layer: RawLayer) -> Result<Document, String> {
        self.refresh(&mut layer)?;
        let (w, h) = self.output_size(&layer)?;
        let size = Size::new(u32::try_from(w).map_err(|_| "too wide")?, u32::try_from(h).map_err(|_| "too tall")?);
        let mut doc = Document::new(name, size, ColorMode::Rgb, SampleType::U16);
        doc.icc_profile = Some(Arc::new(photocraft_cms::Builtin::ProPhotoCompat.profile().to_bytes().to_vec()));
        let layer_name = std::path::Path::new(&layer.source.path).file_name().map_or_else(|| "Raw".to_string(), |n| n.to_string_lossy().into_owned());
        let mut l = Layer::new(layer_name, LayerContent::Raw(Box::new(layer)));
        // Its pixels come from the develop settings: a moved cache would jump back on the next
        // render, so position stays locked until raw layers get a placement parameter.
        l.locks.position = true;
        doc.layers.push(l);
        Ok(doc)
    }
}

/// Fingerprint of everything a render depends on: the source path, the settings and the
/// renderer's own version (so a new build re-renders rather than trusting an old cache).
pub fn cache_key(layer: &RawLayer) -> Result<u64, String> {
    let settings = serde_json::to_string(&layer.develop).map_err(|e| format!("develop settings: {e}"))?;
    let mut h = std::hash::DefaultHasher::new();
    (env!("CARGO_PKG_VERSION"), RENDER_SPACE as u8, &layer.source.path, settings).hash(&mut h);
    Ok(h.finish())
}

/// Interleaved 16-bit RGB into an opaque 16-bit RGBA surface, sample for sample.
pub fn rgb16_to_surface(w: usize, h: usize, rgb: &[u16]) -> Result<Surface, String> {
    let n = w.checked_mul(h).ok_or("render size overflows")?;
    if rgb.len() != n.checked_mul(3).ok_or("render size overflows")? {
        return Err(format!("render has {} samples for {w}×{h} RGB", rgb.len()));
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(n.checked_mul(8).ok_or("render size overflows")?).map_err(|_| format!("not enough memory for a {w}×{h} layer"))?;
    for px in rgb.chunks_exact(3) {
        for v in px.iter().copied().chain(std::iter::once(u16::MAX)) {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
    }
    let rect = Rect::from_xywh(0, 0, u32::try_from(w).map_err(|_| "too wide")?, u32::try_from(h).map_err(|_| "too tall")?);
    Ok(Surface::from_interleaved(PixelFormat::new(ColorMode::Rgb, SampleType::U16, true), rect, &bytes))
}
