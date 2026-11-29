#![forbid(unsafe_code)]
mod binary;
pub mod install;
mod io_store;
mod pak;
mod texture;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
const INDEX_LIMIT: usize = 96 * 1024 * 1024;
const CONTENT_LIMIT: usize = 12 * 1024 * 1024;
type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{code} at byte {offset}")]
pub struct Error {
    pub code: &'static str,
    pub offset: usize,
}
impl Error {
    fn new(code: &'static str, offset: usize) -> Self {
        Self { code, offset }
    }
}
#[derive(Serialize)]
pub struct Container {
    pub name: String,
    pub kind: &'static str,
    pub encrypted: Option<bool>,
    pub version: Option<u32>,
    pub compression: Vec<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub store: String,
    pub containers: Vec<Container>,
    pub icons: BTreeMap<String, String>,
    pub missing: Vec<String>,
    pub first_error: Option<Error>,
    pub error_container: Option<String>,
    pub fingerprint: String,
}
#[derive(Deserialize)]
struct Mapping {
    path: String,
}
pub fn plain(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !m.file_type().is_symlink()
}
fn open(p: &Path) -> Result<File> {
    if !fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && plain(&m)) {
        return Err(Error::new("file_unavailable", 0));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000).share_mode(1);
    }
    let file = options.open(p).map_err(|_| Error::new("open", 0))?;
    if !file.metadata().is_ok_and(|m| m.is_file() && plain(&m)) {
        return Err(Error::new("file_type", 0));
    }
    Ok(file)
}
fn game_path(paks: &Path) -> Result<Vec<PathBuf>> {
    let mut list = vec![];
    for item in fs::read_dir(paks).map_err(|_| Error::new("paks_unavailable", 0))? {
        let p = item.map_err(|_| Error::new("paks_entry", 0))?.path();
        if p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["pak", "utoc", "ucas"]
                .iter()
                .any(|s| e.eq_ignore_ascii_case(s))
        }) && fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && plain(&m))
        {
            if list.len() >= 512 {
                return Err(Error::new("container_limit", 0));
            }
            list.push(p);
        }
    }
    list.sort();
    Ok(list)
}
pub fn fingerprint(paks: &Path) -> Result<String> {
    fingerprint_files(&game_path(paks)?)
}
fn fingerprint_files(files: &[PathBuf]) -> Result<String> {
    let mut hash = Sha256::new();
    for p in files {
        let m = fs::symlink_metadata(p).map_err(|_| Error::new("metadata", 0))?;
        let t = m.modified().map_err(|_| Error::new("metadata", 0))?;
        hash.update(p.to_string_lossy().as_bytes());
        hash.update(m.len().to_le_bytes());
        hash.update(format!("{t:?}").as_bytes());
    }
    Ok(format!("{hash:x}", hash = hash.finalize()))
}
fn cache_png(cache: &Path, bytes: &[u8]) -> Result<String> {
    let digest = format!("{:x}", Sha256::digest(bytes));
    let name = format!("{digest}.png");
    let p = cache.join(&name);
    if let Ok(mut f) = open(&p)
        && let Ok(found) = binary::region(&mut f, 0, bytes.len(), CONTENT_LIMIT)
        && found == bytes
        && fs::metadata(&p).is_ok_and(|m| m.len() == bytes.len() as u64)
    {
        return Ok(name);
    }
    let err = || Error::new("cache_write", 0);
    let mut tmp = tempfile::NamedTempFile::new_in(cache).map_err(|_| err())?;
    tmp.write_all(bytes).map_err(|_| err())?;
    tmp.persist(p).map_err(|_| err())?;
    Ok(name)
}
fn record(out: &mut Report, filename: &str, result: Result<()>) {
    if let Err(e) = result
        && out.first_error.is_none()
    {
        out.first_error = Some(e);
        out.error_container = Some(filename.into());
    }
}
fn package_path(path: &str) -> Option<String> {
    let p = path.strip_prefix("/Game/")?;
    if !p.starts_with("GameLite/")
        || !p.contains("/Inventory/Artifacts/")
        || !p
            .split('/')
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    {
        return None;
    }
    Some(format!(
        "stalker2/content/{}.uasset",
        p.to_ascii_lowercase()
    ))
}
pub fn scan(
    install: &install::Install,
    cache: &Path,
    ids: &[String],
    previous: Option<&Report>,
    mut progress: impl FnMut(usize, usize),
) -> Result<Report> {
    let entries: BTreeMap<String, Mapping> =
        serde_json::from_str(include_str!("../../../data/artifact-icons.json"))
            .map_err(|_| Error::new("mapping", 0))?;
    let requested: BTreeSet<_> = ids
        .iter()
        .filter(|i| i.len() <= 96 && i.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        .take(128)
        .cloned()
        .collect();
    let files = game_path(&install.paks)?;
    let fingerprint = fingerprint_files(&files)?;
    let prior = previous.filter(|report| report.fingerprint == fingerprint);
    let needed = requested
        .into_iter()
        .filter(|id| prior.is_none_or(|r| !r.icons.contains_key(id) && !r.missing.contains(id)))
        .collect::<BTreeSet<_>>();
    let paths: BTreeMap<_, _> = needed
        .iter()
        .filter_map(|id| Some((id.clone(), package_path(&entries.get(id)?.path)?)))
        .collect();
    let wanted = paths.values().cloned().collect::<BTreeSet<_>>();
    let parent = cache
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .ok_or(Error::new("cache_path", 0))?;
    if parent.starts_with(&install.root) || install.root.starts_with(&parent) {
        return Err(Error::new("cache_path", 0));
    }
    fs::create_dir_all(cache).map_err(|_| Error::new("cache_create", 0))?;
    let canonical = cache
        .canonicalize()
        .map_err(|_| Error::new("cache_path", 0))?;
    if canonical.starts_with(&install.root)
        || install.root.starts_with(&canonical)
        || !fs::symlink_metadata(cache).is_ok_and(|m| m.is_dir() && plain(&m))
    {
        return Err(Error::new("cache_path", 0));
    }
    let mut out = Report {
        store: install.store.clone(),
        containers: vec![],
        icons: prior.map(|r| r.icons.clone()).unwrap_or_default(),
        missing: prior.map(|r| r.missing.clone()).unwrap_or_default(),
        first_error: prior.and_then(|r| r.first_error.clone()),
        error_container: prior.and_then(|r| r.error_container.clone()),
        fingerprint,
    };
    let mut found = BTreeMap::<String, String>::new();
    let total = files.iter().filter(|p| !ext(p, "ucas")).count();
    progress(0, total);
    for (i, path) in files.iter().filter(|p| !ext(p, "ucas")).enumerate() {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if ext(path, "utoc") {
            let result = (|| {
                let bytes = io_store::bytes(path)?;
                let valid = bytes.starts_with(io_store::MAGIC);
                let enc = valid.then(|| bytes.get(80).map(|n| n & 2 != 0)).flatten();
                out.containers.push(Container {
                    name: name.clone(),
                    kind: "IoStore",
                    encrypted: enc,
                    compression: Vec::new(),
                    version: if valid {
                        bytes.get(16).map(|b| u32::from(*b))
                    } else {
                        None
                    },
                });
                let toc = io_store::Toc::read(&bytes)?;
                if let Some(container) = out.containers.last_mut() {
                    container.compression = toc.compression();
                }

                if wanted.is_empty() {
                    return Ok(());
                }
                let candidates = toc.index(&wanted)?;
                for (k, idx) in candidates {
                    if found.contains_key(&k) {
                        continue;
                    }
                    let result = (|| {
                        let data = toc.read_chunk(path, idx)?;
                        let image = texture::convert(&data, || {
                            toc.read_chunk(
                                path,
                                toc.bulk(idx).ok_or(Error::new("bulk_unavailable", 0))?,
                            )
                        })?;
                        found.insert(k, cache_png(cache, &image)?);
                        Ok(())
                    })();
                    record(&mut out, &name, result);
                }
                Ok(())
            })();
            if !out.containers.iter().any(|c| c.name == name) {
                out.containers.push(Container {
                    name: name.clone(),
                    kind: "IoStore",
                    compression: Vec::new(),
                    encrypted: None,
                    version: None,
                })
            }
            record(&mut out, &name, result);
        } else {
            let footer = open(path).and_then(|mut f| pak::Pak::footer(&mut f));
            out.containers.push(Container {
                name: name.clone(),
                kind: "PAK",
                compression: Vec::new(),
                encrypted: footer.as_ref().ok().map(|f| f.encrypted),
                version: footer.as_ref().ok().map(|f| f.version),
            });
            let result = footer.and_then(|f| {
                if f.encrypted {
                    return Err(Error::new("encrypted", f.offset as usize));
                }
                if wanted.is_empty() {
                    return Ok(());
                }
                let remaining = wanted
                    .iter()
                    .filter(|p| !found.contains_key(*p))
                    .cloned()
                    .collect();
                f.extract(path, &remaining, |k, raw| {
                    let result = texture::convert(&raw, || Err(Error::new("bulk_unavailable", 0)))
                        .and_then(|b| cache_png(cache, &b));
                    match result {
                        Ok(image) => {
                            found.insert(k, image);
                        }
                        Err(e) => record(&mut out, &name, Err(e)),
                    }
                })
            });
            record(&mut out, &name, result);
        }
        progress(i + 1, total);
    }
    if fingerprint_files(&game_path(&install.paks)?)? != out.fingerprint {
        return Err(Error::new("containers_changed", 0));
    }
    for id in needed {
        if let Some(name) = paths.get(&id).and_then(|k| found.get(k)) {
            out.icons.insert(id, name.clone());
        } else {
            out.missing.push(id);
        }
    }
    Ok(out)
}
fn ext(p: &Path, ext: &str) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))
}

#[cfg(test)]
mod tests;
