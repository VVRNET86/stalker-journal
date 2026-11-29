use super::*;

const ID: &str = "EArtifactJellyFish";
const BASE: &str = "Stalker2/Content/GameLite/FPS_Game/UIRemaster/UITextures/Inventory/Artifacts";
const NAME: &str = "JellyFish_artifact.uasset";
fn int(v: &mut Vec<u8>, n: u32) {
    v.extend(n.to_le_bytes())
}
fn string(v: &mut Vec<u8>, s: &str) {
    int(v, s.len() as u32 + 1);
    v.extend(s.as_bytes());
    v.push(0)
}
fn dds() -> Vec<u8> {
    let mut data = vec![0; 136];
    data[..4].copy_from_slice(b"DDS ");
    data[4..8].copy_from_slice(&124u32.to_le_bytes());
    data[12..16].copy_from_slice(&4u32.to_le_bytes());
    data[16..20].copy_from_slice(&4u32.to_le_bytes());
    data[84..88].copy_from_slice(b"DXT1");
    data[128..130].copy_from_slice(&0xf800u16.to_le_bytes());
    data
}
fn utoc(data: &[u8], flags: u8, cycle: bool) -> Vec<u8> {
    let mut dirs = vec![];
    string(&mut dirs, &format!("../../../{BASE}"));
    int(&mut dirs, 1);
    for value in [u32::MAX, u32::MAX, if cycle { 0 } else { u32::MAX }, 0] {
        int(&mut dirs, value)
    }
    int(&mut dirs, 1);
    for value in [0, u32::MAX, 0] {
        int(&mut dirs, value)
    }
    int(&mut dirs, 1);
    string(&mut dirs, NAME);
    let mut h = vec![0; 144];
    h[..16].copy_from_slice(io_store::MAGIC);
    h[16] = 5;
    h[80] = flags;
    for (i, value) in [144, 1, 1, 12, 0, 0, 4096, dirs.len() as u32, 1]
        .into_iter()
        .enumerate()
    {
        h[20 + i * 4..24 + i * 4].copy_from_slice(&value.to_le_bytes());
    }
    h.extend([0; 12]);
    h.extend([0; 5]);
    h.extend((data.len() as u64).to_be_bytes()[3..].iter());
    h.extend([0; 5]);
    for _ in 0..2 {
        h.extend((data.len() as u32).to_le_bytes()[..3].iter());
    }
    h.push(0);
    h.extend(dirs);
    h
}
fn legacy_pak(data: &[u8]) -> Vec<u8> {
    let mut entry = vec![];
    entry.extend(0u64.to_le_bytes());
    entry.extend((data.len() as u64).to_le_bytes());
    entry.extend((data.len() as u64).to_le_bytes());
    entry.extend([0; 29]);
    let mut pak = entry.clone();
    pak.extend(data);
    let mut index = vec![];
    string(&mut index, &format!("../../../{BASE}"));
    int(&mut index, 1);
    string(&mut index, NAME);
    index.extend(entry);
    let index_start = pak.len();
    pak.extend(&index);
    int(&mut pak, 0x5a6f12e1);
    int(&mut pak, 3);
    pak.extend((index_start as u64).to_le_bytes());
    pak.extend((index.len() as u64).to_le_bytes());
    pak.extend([0; 20]);
    pak
}
fn fixture()
-> std::result::Result<(tempfile::TempDir, install::Install, PathBuf), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let game = root.path().join("game");
    let paks = game.join("Stalker2/Content/Paks");
    fs::create_dir_all(&paks)?;
    fs::write(paks.join("test.utoc"), utoc(&dds(), 8, false))?;
    fs::write(paks.join("test.ucas"), dds())?;
    let install = install::Install::open(&game, "Synthetic")?;
    let local = root.path().join("local");
    fs::create_dir(&local)?;
    Ok((root, install, local.join("artifact-cache")))
}
#[test]
fn iostore_extracts_only_requested_texture_and_invalidates()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let (_root, game, cache) = fixture()?;
    let toc_path = game.paks.join("test.utoc");
    let ucas_path = game.paks.join("test.ucas");
    let toc = fs::read(&toc_path)?;
    let ucas = fs::read(&ucas_path)?;
    let time = fs::metadata(&ucas_path)?.modified()?;
    let ids = [ID.to_owned(), "Unmapped".to_owned()];
    let mut steps = vec![];
    let report = scan(&game, &cache, &ids, None, |a, b| steps.push([a, b]))?;
    assert_eq!(steps, [[0, 1], [1, 1]]);
    assert_eq!(report.missing, ["Unmapped"]);
    let png = fs::read(cache.join(&report.icons[ID]))?;
    assert!(png.starts_with(b"\x89PNG"));
    assert_eq!(fs::read(&toc_path)?, toc);
    assert_eq!(fs::read(&ucas_path)?, ucas);
    assert_eq!(fs::metadata(&ucas_path)?.modified()?, time);
    assert_eq!(fs::read_dir(&game.paks)?.count(), 2);
    let mut changed = dds();
    changed[129] = 0x07;
    changed.push(0);
    fs::write(&ucas_path, changed)?;
    let next = scan(&game, &cache, &ids, None, |_, _| {})?;
    assert_ne!(next.fingerprint, report.fingerprint);
    assert_ne!(next.icons[ID], report.icons[ID]);
    let invalid = game.paks.join("unexpected");
    assert!(scan(&game, &invalid, &ids, None, |_, _| {}).is_err());
    assert!(!invalid.exists());
    Ok(())
}
#[test]
fn pak_legacy_and_encryption_and_corruption() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let (_root, game, cache) = fixture()?;
    fs::remove_file(game.paks.join("test.utoc"))?;
    fs::remove_file(game.paks.join("test.ucas"))?;
    let path = game.paks.join("test.pak");
    fs::write(&path, legacy_pak(&dds()))?;
    assert_eq!(
        scan(&game, &cache, &[ID.into()], None, |_, _| {})?
            .icons
            .len(),
        1
    );
    fs::write(&path, b"broken")?;
    assert_eq!(
        scan(&game, &cache, &[ID.into()], None, |_, _| {})?
            .first_error
            .ok_or("missing error")?
            .code,
        "pak_footer"
    );
    fs::remove_file(&path)?;
    assert!(install::Install::open(&game.root, "Manual").is_err());
    let sent = game.paks.join("test.utoc");
    fs::write(&sent, utoc(&dds(), 10, false))?;
    let r = scan(&game, &cache, &[ID.into()], None, |_, _| {})?;
    assert_eq!(r.containers[0].encrypted, Some(true));
    assert_eq!(r.first_error.ok_or("missing error")?.offset, 80);
    fs::write(&sent, utoc(&dds(), 8, true))?;
    assert_eq!(
        scan(&game, &cache, &[ID.into()], None, |_, _| {})?
            .first_error
            .ok_or("missing error")?
            .code,
        "directory_tree"
    );
    fs::write(&sent, utoc(&dds(), 8, false))?;
    assert_eq!(
        scan(&game, &cache, &[ID.into()], None, |_, _| {})?
            .first_error
            .ok_or("missing error")?
            .code,
        "file_unavailable"
    );
    Ok(())
}
#[test]
fn validates_paths_and_truncated_indices() {
    assert!(package_path("/Game/GameLite/Inventory/Artifacts/../evil").is_none());
    assert!(package_path("/Game/GameLite/Audio/Sound").is_none());
    assert!(package_path("/Game/GameLite/Inventory/Artifacts/Test").is_some());
    let bytes = utoc(&dds(), 8, false);
    for n in 0..bytes.len() {
        assert!(io_store::Toc::read(&bytes[..n]).is_err())
    }
}

#[test]
fn iostore_without_directory_index_has_no_named_chunks()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut bytes = utoc(&dds(), 0, false);
    let index_len = u32::from_le_bytes(bytes[48..52].try_into()?) as usize;
    bytes[48..52].fill(0);
    bytes.truncate(bytes.len() - index_len);
    let toc = io_store::Toc::read(&bytes)?;
    assert!(toc.index(&BTreeSet::from([NAME.to_owned()]))?.is_empty());
    Ok(())
}

#[test]
fn cooked_zen_inline_and_bounded_zlib() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut export = vec![];
    for field in [4, 4, 0] {
        int(&mut export, field);
    }
    string(&mut export, "PF_DXT1");
    int(&mut export, 0);
    int(&mut export, 1);
    export.extend_from_slice(&dds()[128..]);
    let mut bytes = vec![0; 152];
    for (at, value) in [
        (4, 152u32),
        (24, 80),
        (28, 80),
        (32, 80),
        (36, 152),
        (60, 0xc1640000),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[88..96].copy_from_slice(&(export.len() as u64).to_le_bytes());
    bytes.extend(&export);
    let img = texture::convert(&bytes, || Err(Error::new("unexpected_bulk", 0)))?;
    assert_eq!(
        img,
        texture::convert(&dds(), || Err(Error::new("unexpected_bulk", 0)))?
    );
    let mut mapped = bytes[..80].to_vec();
    mapped.extend(32u64.to_le_bytes());
    let pixel_offset = export.len() - 8;
    mapped.extend((pixel_offset as u64).to_le_bytes());
    mapped.extend(u64::MAX.to_le_bytes());
    mapped.extend(8u64.to_le_bytes());
    mapped.extend(0x48u64.to_le_bytes());
    mapped.extend_from_slice(&bytes[80..152]);
    for (at, value) in [(4, 192u32), (24, 120), (28, 120), (32, 120), (36, 192)] {
        mapped[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    mapped.extend_from_slice(&export);
    assert_eq!(
        texture::convert(&mapped, || Err(Error::new("unexpected_bulk", 0)))?,
        img
    );
    let mut writer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    writer.write_all(&export)?;
    let encoded = writer.finish()?;
    assert_eq!(
        io_store::decode(b"Zlib", &encoded, export.len(), 99)?,
        export
    );
    assert!(io_store::decode(b"Zlib", &encoded, export.len() - 1, 99).is_err());
    Ok(())
}
