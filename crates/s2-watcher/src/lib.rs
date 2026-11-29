use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};
pub fn plain(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !m.file_type().is_symlink()
}
pub fn saves(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(root)? {
        let p = entry?.path();
        let m = fs::symlink_metadata(&p)?;
        if plain(&m) && m.is_file() && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("sav"))
        {
            paths.push(p)
        }
    }
    paths.sort();
    Ok(paths)
}
/// Look for Data under SaveGames and descend through optional account directories.
pub fn discover(saved: &Path) -> Vec<PathBuf> {
    fn visit(p: &Path, depth: usize, under_data: bool, out: &mut Vec<PathBuf>) {
        if depth > 6 || !fs::symlink_metadata(p).is_ok_and(|m| plain(&m) && m.is_dir()) {
            return;
        }
        let data = under_data
            || (p
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Data"))
                && p.parent()
                    .and_then(Path::file_name)
                    .is_some_and(|n| n.eq_ignore_ascii_case("SaveGames")));
        if data && saves(p).is_ok_and(|v| !v.is_empty()) {
            out.push(p.to_owned())
        }
        if let Ok(entries) = fs::read_dir(p) {
            for e in entries.flatten() {
                if fs::symlink_metadata(e.path()).is_ok_and(|m| plain(&m) && m.is_dir()) {
                    visit(&e.path(), depth + 1, data, out)
                }
            }
        }
    }
    let mut out = vec![];
    visit(saved, 0, false, &mut out);
    out.sort();
    out
}
pub fn watch(
    root: &Path,
    signal: impl Fn() + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if e.map_or(true, |v| {
            !matches!(v.kind, notify::EventKind::Access(_))
                && v.paths
                    .iter()
                    .any(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sav")))
        }) {
            signal()
        }
    })?;
    w.watch(root, RecursiveMode::NonRecursive)?;
    Ok(w)
}
fn stamp(m: &Metadata) -> io::Result<(u64, SystemTime)> {
    Ok((m.len(), m.modified()?))
}
pub fn copy_stable(root: &Path, p: &Path) -> io::Result<(SystemTime, Vec<u8>)> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "outside save folder or unsupported entry",
        )
    };
    let meta = fs::symlink_metadata(p)?;
    if !plain(&meta)
        || !meta.is_file()
        || !p.extension().is_some_and(|s| s.eq_ignore_ascii_case("sav"))
        || p.canonicalize()?.parent() != Some(root.canonicalize()?.as_path())
    {
        return Err(invalid());
    }
    let initial = stamp(&meta)?;
    if initial.0 > s2_save::LIMIT as u64 {
        return Err(io::Error::other("save exceeds 64 MiB"));
    }
    thread::sleep(Duration::from_millis(250));
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x00200000);
    }
    let src = options.open(p)?;
    let busy = || io::Error::new(io::ErrorKind::WouldBlock, "save is changing");
    if !plain(&src.metadata()?) || stamp(&src.metadata()?)? != initial {
        return Err(busy());
    }
    let mut temp = tempfile::tempfile()?;
    let n = io::copy(&mut (&src).take(initial.0 + 1), &mut temp)?;
    if n != initial.0
        || stamp(&src.metadata()?)? != initial
        || stamp(&fs::symlink_metadata(p)?)? != initial
    {
        return Err(busy());
    }
    temp.rewind()?;
    let mut bytes = Vec::with_capacity(n as usize);
    File::read_to_end(&mut temp, &mut bytes)?;
    Ok((initial.1, bytes))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn originals_untouched() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let data = root.path().join("EOS/SaveGames/Data/abcd");
        fs::create_dir_all(&data)?;
        let file = data.join("abc.SAV");
        fs::write(&file, b"source")?;
        fs::write(data.join("abc.sav.bak"), b"backup")?;
        let before = stamp(&file.metadata()?)?;
        assert_eq!(discover(root.path()), std::slice::from_ref(&data));
        assert_eq!(saves(&data)?, std::slice::from_ref(&file));
        assert_eq!(copy_stable(&data, &file)?.1, b"source");
        assert_eq!(fs::read(&file)?, b"source");
        assert_eq!(before, stamp(&file.metadata()?)?);
        assert_eq!(fs::read(data.join("abc.sav.bak"))?, b"backup");
        Ok(())
    }
}

#[cfg(test)]
mod notification_tests {
    #[test]
    fn detects_arriving_snapshot() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _watch = super::watch(dir.path(), move || {
            let _ = tx.try_send(());
        })?;
        let file = dir.path().join("arrival.sav");
        let data = include_bytes!("../../../data/simulation/5.gvas");
        std::fs::write(&file, data)?;
        rx.recv_timeout(std::time::Duration::from_secs(5))?;
        let (_, copy) = super::copy_stable(dir.path(), &file)?;
        assert_eq!(
            s2_save::parse(&copy)?
                .snapshot
                .ok_or("missing snapshot")?
                .slot,
            "quick"
        );
        Ok(())
    }
}
