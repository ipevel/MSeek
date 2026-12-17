#[test]
fn shared_core_fixtures_are_available() {
    for fixture in [
        include_str!("../../../core/testdata/control-vectors.json"),
        include_str!("../../../core/testdata/core-vectors.json"),
        include_str!("../../../core/testdata/mseek-template.yaml"),
    ] {
        assert!(!fixture.trim().is_empty());
    }
}
