//! Raw layers (United Editer decision D2): a camera raw that stays parametric inside the document.
//!
//! The layer holds a reference to the original file and LightCraft's full develop settings. Its
//! pixels are only a disposable render cache, rebuilt by LightCraft's pipeline whenever the
//! settings change (the bridge in `united-rawlayer` does the rendering; this crate only holds
//! the data, so it stays free of any decoder or renderer).
//!
//! On disk a raw layer is a [`RawLayerRecord`]: a format version, the source and the settings.
//! The cache is never stored (decision D11: caches are never the record).

use serde::{Deserialize, Serialize};

pub use lightcraft_develop::DevelopSettings;

use crate::Surface;

/// The format version written by [`RawLayer::to_record`]. Bump it and add a migration in
/// [`RawLayer::from_record`] whenever [`RawLayerRecord`]'s meaning changes.
pub const RAW_LAYER_FORMAT: u32 = 1;

/// The original file a raw layer develops. It is only ever read, never written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSource {
    /// Path of the original as the user opened it (Windows spelling kept as given).
    pub path: String,
}

/// A camera raw developed live by LightCraft's pipeline.
#[derive(Clone, Debug, PartialEq)]
pub struct RawLayer {
    pub source: RawSource,
    /// Every develop setting (sliders, masks, spots, geometry), with its process version.
    pub develop: DevelopSettings,
    /// Rendered appearance in document pixels. Disposable: delete it and it is rendered again.
    pub cache: Option<Surface>,
    /// Fingerprint of what `cache` was rendered from (source, settings, size), set by the
    /// renderer. A cache whose key no longer matches is stale.
    pub cache_key: Option<u64>,
}

impl RawLayer {
    /// A raw layer with no cache yet.
    pub fn new(source: RawSource, develop: DevelopSettings) -> Self {
        Self { source, develop, cache: None, cache_key: None }
    }

    /// The stored form: version, source and settings, without the cache.
    pub fn to_record(&self) -> RawLayerRecord {
        RawLayerRecord { format: RAW_LAYER_FORMAT, source: self.source.clone(), develop: self.develop.clone() }
    }

    /// A raw layer from its stored form. Records from a newer build are refused rather than read
    /// half-understood.
    pub fn from_record(r: RawLayerRecord) -> Result<Self, String> {
        match r.format {
            RAW_LAYER_FORMAT => Ok(Self::new(r.source, r.develop)),
            v if v > RAW_LAYER_FORMAT => {
                Err(format!("this raw layer was saved by a newer United Editer (format {v}; this build reads up to {RAW_LAYER_FORMAT})"))
            }
            v => Err(format!("unknown raw layer format {v}")),
        }
    }
}

/// A raw layer as stored on disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawLayerRecord {
    pub format: u32,
    pub source: RawSource,
    pub develop: DevelopSettings,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> RawLayer {
        let mut develop = DevelopSettings::default();
        develop.light.exposure = 0.75;
        RawLayer::new(RawSource { path: r"C:\UE\photos\IMG_0001.CR2".into() }, develop)
    }

    #[test]
    fn record_round_trips_through_json_without_the_cache() {
        let mut l = layer();
        l.cache = Some(Surface::new(crate::PixelFormat::RGBA16));
        l.cache_key = Some(7);
        let json = serde_json::to_string(&l.to_record()).unwrap();
        assert!(json.contains("\"format\":1"));
        let back = RawLayer::from_record(serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(back, layer());
        assert!(back.cache.is_none() && back.cache_key.is_none());
    }

    #[test]
    fn newer_formats_are_refused() {
        let mut r = layer().to_record();
        r.format = RAW_LAYER_FORMAT + 1;
        let e = RawLayer::from_record(r).unwrap_err();
        assert!(e.contains("newer United Editer"), "{e}");
    }
}
