use sable_core::samples::{sample, SAMPLE_NAMES};

#[test]
fn every_sample_builds_with_detail_and_several_layers() {
    for name in SAMPLE_NAMES {
        let doc = sample(name).unwrap_or_else(|| panic!("{name} missing"));
        assert!(doc.width >= 600 && doc.height >= 400, "{name} too small");
        assert!(doc.layer_count() >= 2, "{name} should be layered");
        let flat = doc.composite().unwrap();
        let first = flat.get(0, 0);
        let varied = (0..flat.height() as i64).step_by(37).any(|y| {
            (0..flat.width() as i64)
                .step_by(41)
                .any(|x| flat.get(x, y) != first)
        });
        assert!(varied, "{name} is a flat colour");
    }
}

#[test]
fn samples_are_deterministic_and_unknown_names_are_none() {
    let a = sample(SAMPLE_NAMES[0]).unwrap().composite().unwrap();
    let b = sample(SAMPLE_NAMES[0]).unwrap().composite().unwrap();
    assert_eq!(a.data(), b.data());
    assert!(sample("nope").is_none());
}
