//! Phase 2 gate, first part: a raw layer renders exactly as LightCraft exports the same photo.
//!
//! Uses a synthetic Bayer DNG written by LightCraft's own DNG writer, so it runs in CI without
//! any real photo (test photos never go into this public repo). Jorge's CR2s are checked on his
//! laptop with the same comparison.

use std::path::PathBuf;

use lightcraft_engine::Session;
use lightcraft_engine::catalog::PhotoId;
use lightcraft_engine::export::{ExportOptions, export_photo};
use photocraft_doc::{LayerContent, Rect};
use united_rawlayer::{RawRenderer, cache_key};

/// A fresh folder for one test, removed by the caller.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("united-rawlayer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 96 × 64 Bayer DNG with a smooth gradient and some texture (LightCraft's writer).
fn write_dng(dir: &std::path::Path) -> String {
    use lightcraft_raw::*;
    let (w, h) = (96usize, 64usize);
    let data: Vec<u16> = (0..w * h).map(|i| 300 + ((i % w) * 120 + (i / w) * 90 + (i * 37) % 400) as u16).collect();
    let raw = RawImage {
        format: RawFormat::Dng,
        width: w,
        height: h,
        cpp: 1,
        data: RawData::U16(data),
        cfa: Some(Cfa::bayer("RGGB").unwrap()),
        bits: 14,
        black: BlackLevel::uniform(256.0),
        white: vec![16000.0],
        active_area: lightcraft_raw::Rect::new(0, 0, w, h),
        crop: lightcraft_raw::Rect::new(0, 0, w, h),
        orientation: Orientation::Normal,
        color: ColorData {
            illuminant: [17, 21],
            color_matrix: [
                Some(Mat3([[0.9, 0.2, -0.15], [-0.3, 1.25, 0.08], [0.02, -0.12, 0.85]])),
                Some(Mat3([[0.7, 0.3, -0.1], [-0.35, 1.3, 0.1], [0.05, -0.2, 1.0]])),
            ],
            as_shot_neutral: Some([0.5, 1.0, 0.7]),
            ..Default::default()
        },
        wb_multipliers: None,
        linearized: false,
        opcodes: OpcodeLists::default(),
        metadata: Metadata::default(),
    };
    let bytes = write_dng(&raw, &DngWriteOptions::default()).unwrap();
    let path = dir.join("Synthetic.dng");
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

/// LightCraft's own export of `path` with `develop`: a 16-bit ProPhoto PNG, decoded to RGB16.
fn lightcraft_export(path: &str, develop: &lightcraft_engine::develop::DevelopSettings) -> (usize, usize, Vec<u16>) {
    let mut s = Session::new().with_fs().with_default_denoise_models();
    let r = s.execute("library.import", &serde_json::json!({ "paths": [path] })).unwrap();
    let id = PhotoId(r["imported"][0].as_u64().unwrap());
    s.set_develop(id, develop.clone(), "test").unwrap();
    let o = ExportOptions::from_params(&serde_json::json!({ "format": "png", "bitDepth": 16, "colorSpace": "prophoto" })).unwrap();
    let e = export_photo(&mut s, id, &o, 1).unwrap();
    let img = image::load_from_memory_with_format(&e.bytes, image::ImageFormat::Png).unwrap().into_rgb16();
    (e.width, e.height, img.into_raw())
}

/// The raw layer's cache as RGB16 (alpha checked opaque and dropped).
fn layer_rgb16(surface: &photocraft_doc::Surface, w: usize, h: usize) -> Vec<u16> {
    let px = surface.read_region(Rect::from_xywh(0, 0, w as u32, h as u32));
    let mut out = Vec::with_capacity(w * h * 3);
    for p in px.chunks_exact(4) {
        assert_eq!(p[3], 1.0, "raw layers are opaque");
        out.extend(p[..3].iter().map(|v| (v * 65535.0).round() as u16));
    }
    out
}

fn edited(develop: &mut lightcraft_engine::develop::DevelopSettings) {
    develop.light.exposure = 0.6;
    develop.light.contrast = 25.0;
    develop.color.vibrance = 30.0;
}

#[test]
fn raw_layer_matches_lightcraft_export() {
    let dir = scratch("parity");
    let path = write_dng(&dir);
    let mut r = RawRenderer::new();
    let mut renders = Vec::new();
    for edit in [false, true] {
        let mut layer = r.open(&path).unwrap();
        if edit {
            edited(&mut layer.develop);
        }
        let surface = r.render(&layer).unwrap();
        let (w, h, want) = lightcraft_export(&path, &layer.develop);
        assert_eq!(r.output_size(&layer).unwrap(), (w, h));
        let got = layer_rgb16(&surface, w, h);
        let diff = got.iter().zip(&want).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert_eq!(diff, 0, "edit={edit}: raw layer differs from LightCraft's export by up to {diff}/65535");
        let (lo, hi) = got.iter().fold((u16::MAX, 0), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        assert!(hi - lo > 4000, "edit={edit}: render is nearly flat ({lo}..{hi}), so equality proves little");
        renders.push(got);
    }
    let changed = renders[0].iter().zip(&renders[1]).filter(|(a, b)| a != b).count();
    assert!(changed > renders[0].len() / 2, "the edit changed only {changed} samples: settings did not reach the render");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refresh_renders_only_when_settings_change() {
    let dir = scratch("refresh");
    let path = write_dng(&dir);
    let mut r = RawRenderer::new();
    let mut layer = r.open(&path).unwrap();
    assert!(r.refresh(&mut layer).unwrap(), "first refresh renders");
    assert!(!r.refresh(&mut layer).unwrap(), "unchanged settings reuse the cache");
    let before = cache_key(&layer).unwrap();
    edited(&mut layer.develop);
    assert_ne!(cache_key(&layer).unwrap(), before);
    assert!(r.refresh(&mut layer).unwrap(), "changed settings re-render");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn document_holds_one_parametric_raw_layer_and_writes_nothing_beside_the_original() {
    let dir = scratch("document");
    let path = write_dng(&dir);
    let mut r = RawRenderer::new();
    let mut layer = r.open(&path).unwrap();
    edited(&mut layer.develop);
    let doc = r.document("Synthetic", layer.clone()).unwrap();
    assert_eq!(doc.layers.len(), 1);
    let LayerContent::Raw(raw) = &doc.layers[0].content else { panic!("expected a raw layer") };
    assert_eq!(raw.develop, layer.develop, "settings stay on the layer, not baked");
    assert!(raw.cache.is_some());
    assert!(doc.icc_profile.is_some());
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, vec![std::ffi::OsString::from("Synthetic.dng")], "no sidecar or cache next to the original");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unreadable_files_are_errors_not_panics() {
    let dir = scratch("bad");
    let bad = dir.join("not-a-raw.dng");
    std::fs::write(&bad, b"not a raw file").unwrap();
    let mut r = RawRenderer::new();
    let opened = r.open(&bad.to_string_lossy()).and_then(|l| r.render(&l).map(|_| ()));
    assert!(opened.is_err());
    assert!(r.open(&dir.join("missing.dng").to_string_lossy()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
