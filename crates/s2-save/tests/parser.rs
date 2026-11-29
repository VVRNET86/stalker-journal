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
