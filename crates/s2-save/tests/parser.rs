use proptest::prelude::*;
use s2_save::{Kind, LIMIT, parse};
const SAMPLE: &[u8] = include_bytes!("../../../data/simulation/3.gvas");
#[test]
fn compatible() -> Result<(), Box<dyn std::error::Error>> {
    let reference = gvas::GvasFile::read(
        &mut std::io::Cursor::new(SAMPLE),
        gvas::game_version::GameVersion::Default,
    )?;
    let parsed = parse(SAMPLE)?;
    let Some(gvas::properties::Property::StrProperty(property)) =
        reference.properties.get("SnapshotV1")
    else {
        return Err("missing reference property".into());
    };
    let reference_value: serde_json::Value =
        serde_json::from_str(property.value.as_deref().ok_or("missing reference value")?)?;
    assert_eq!(reference_value, serde_json::to_value(&parsed.snapshot)?);
    assert!(
        matches!(reference.header,gvas::GvasHeader::Version3{ ref save_game_class_name,..} if Some(save_game_class_name)==parsed.header.class.as_ref())
    );
    assert_eq!(
        serde_json::to_value(parsed.snapshot)?,
        serde_json::from_str::<serde_json::Value>(include_str!("../../../data/simulation/3.json"))?
    );
    Ok(())
}
#[test]
fn every_prefix() {
    for n in 0..SAMPLE.len() {
        assert!(parse(&SAMPLE[..n]).is_err());
    }
}
#[test]
fn oversized() {
    assert!(matches!(parse(&vec![0;LIMIT+1]), Err(e) if e.kind==Kind::Limit));
}
proptest! {#[test]fn corrupt(bytes in prop::collection::vec(any::<u8>(),0..4096),index in any::<usize>()){let _=parse(&bytes);let mut mixed=SAMPLE.to_vec();let at=index%mixed.len();mixed.splice(at..at+1,bytes);let _=parse(&mixed);}}

#[test]
fn unknown_version_preserves_header() -> Result<(), Box<dyn std::error::Error>> {
    let f = parse(b"GVAS\x63\x00\x00\x00")?;
    assert_eq!(f.header.version, 99);
    assert!(f.snapshot.is_none());
    Ok(())
}
#[test]
fn observed_wrapper_limits() {
    for b in [
        &[][..],
        &[0; 2],
        &[255, 255, 255, 255, 140, 6],
        &[1, 0, 0, 0, 140, 6],
        &[4, 0, 0, 0, 140, 6],
    ] {
        assert!(s2_save::inspect_packed(b).is_err());
    }
}
proptest! { #[test]fn corrupt_packed(size in 4u32..65536,tail in prop::collection::vec(any::<u8>(),0..300)){
 let mut b=size.to_le_bytes().to_vec();b.extend([140,6]);b.extend(tail);
 let _=s2_save::inspect_packed(&b);
}}
#[test]
fn compare_observed_sample_if_present() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/8914F66146CC2654058AD3B40EE4F545.sav");
    if !path.exists() {
        return Ok(());
    }
    let report = s2_save::inspect_packed(&std::fs::read(path)?)?;
    let catalog: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../data/artifacts.json"))?;
    assert_eq!(report.decoded_size, 27_144_942);
    assert_eq!(report.marker, 190);
    assert_eq!(
        report.identifiers,
        catalog
            .iter()
            .filter_map(|r| r["id"].as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        report
            .sections
            .iter()
            .any(|s| s == "struct FModelItemContainer")
    );
    Ok(())
}
