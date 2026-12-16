//! United Editer raw layers in .pcraft: the record (source + develop settings) round-trips, the
//! render cache is not stored. (A record from a newer build is refused: `photocraft-doc`'s
//! `raw_layer` tests.)

use photocraft_doc::raw_layer::DevelopSettings;
use photocraft_doc::{ColorMode, Document, Layer, LayerContent, PixelFormat, RawLayer, RawSource, SampleType, Size, Surface};
use photocraft_format::{SaveOptions, load_from_bytes, save_to_bytes};

fn doc_with_raw() -> (Document, RawLayer) {
    let mut develop = DevelopSettings::default();
    develop.light.exposure = 1.25;
    develop.color.vibrance = 18.0;
    let mut raw = RawLayer::new(RawSource { path: r"C:\UE\photos\IMG_0001.CR2".into() }, develop);
    raw.cache = Some(Surface::new(PixelFormat::RGBA16));
    raw.cache_key = Some(42);
    let mut doc = Document::new("raw", Size::new(8, 8), ColorMode::Rgb, SampleType::U16);
    doc.layers.push(Layer::new("IMG_0001.CR2", LayerContent::Raw(Box::new(raw.clone()))));
    (doc, raw)
}

#[test]
fn raw_layer_record_round_trips_without_its_cache() {
    let (doc, raw) = doc_with_raw();
    let bytes = save_to_bytes(&doc, &SaveOptions::default()).unwrap();
    let back = load_from_bytes(&bytes).unwrap();
    let LayerContent::Raw(r) = &back.layers[0].content else { panic!("raw layer came back as {}", back.layers[0].content.kind_name()) };
    assert_eq!(r.source, raw.source);
    assert_eq!(r.develop, raw.develop);
    assert!(r.cache.is_none() && r.cache_key.is_none(), "the cache is rebuilt, never stored");
}
