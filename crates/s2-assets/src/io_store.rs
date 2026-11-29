use super::{
    CONTENT_LIMIT, Error, INDEX_LIMIT, Result,
    binary::{Reader, be, le, region},
    open,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};
const NIL: usize = u32::MAX as usize;
pub const MAGIC: &[u8; 16] = b"-==--==--==--==-";
pub struct Toc<'a> {
    pub ids: &'a [u8],
    offsets: &'a [u8],
    blocks: &'a [u8],
    methods: &'a [u8],
    method_len: usize,
    block_size: u64,
    partition: u64,
    dirs: &'a [u8],
    dirs_at: usize,
}
impl<'a> Toc<'a> {
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        if r.take(16)? != MAGIC {
            return Err(Error::new("utoc_magic", 0));
        }
        let version = r.u32()? & 255;
        let header = r.u32()? as usize;
        let entries = r.u32()? as usize;
        let blocks = r.u32()? as usize;
        let block_width = r.u32()?;
        let method_count = r.u32()? as usize;
        let method_len = r.u32()? as usize;
        let block_size = u64::from(r.u32()?);
        let dirs = r.u32()? as usize;
        r.take(28)?;
        let flags = r.u32()?;
        if flags & 2 != 0 {
            return Err(Error::new("encrypted", 80));
        }
        if flags & 4 != 0 {
            return Err(Error::new("signed_toc_unsupported", 80));
        }
        let seeds = r.u32()? as usize;
        let partition = r.u64()?;
        let overflow = r.u32()? as usize;
        if !(3..=8).contains(&version)
            || header != 144
            || block_width != 12
            || block_size == 0
            || block_size > CONTENT_LIMIT as u64
            || method_count > 32
            || method_len > 64
            || (dirs != 0 && flags & 8 == 0)
        {
            return Err(Error::new("utoc_layout", 16));
        }
        r.at = header;
        let ids = r.table(entries, 12)?;
        let offsets = r.table(entries, 10)?;
        r.table(seeds, 4)?;
        r.table(overflow, 4)?;
        let blocks = r.table(blocks, 12)?;
        let methods = r.table(method_count, method_len)?;
        let dirs_at = r.at;
        let dirs = r.take(dirs)?;
        Ok(Self {
            ids,
            offsets,
            blocks,
            methods,
            method_len,
            block_size,
            partition,
            dirs,
            dirs_at,
        })
    }
    pub fn compression(&self) -> Vec<String> {
        if self.method_len == 0 {
            return vec![];
        }
        self.methods
            .chunks_exact(self.method_len)
            .filter_map(|entry| {
                let name = entry.split(|&b| b == 0).next()?;
                (!name.is_empty() && name.iter().all(u8::is_ascii_alphanumeric))
                    .then(|| String::from_utf8_lossy(name).into_owned())
            })
            .collect()
    }
    pub fn index(&self, wanted: &BTreeSet<String>) -> Result<BTreeMap<String, usize>> {
        if self.dirs.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.directory(wanted).map_err(|mut e| {
            e.offset += self.dirs_at;
            e
        })
    }
    fn directory(&self, wanted: &BTreeSet<String>) -> Result<BTreeMap<String, usize>> {
        let mut r = Reader::new(self.dirs);
        let mount = r.string()?;
        let nd = r.u32()? as usize;
        let dirs = r.table(nd, 16)?;
        let nf = r.u32()? as usize;
        let files = r.table(nf, 12)?;
        let ns = r.u32()? as usize;
        if ns > 500_000 || ns > (r.data.len() - r.at) / 4 {
            return Err(Error::new("directory_strings", r.at));
        }
        let mut strings = Vec::new();
        for _ in 0..ns {
            strings.push(r.string()?)
        }
        let mut pending = if nd == 0 {
            vec![]
        } else {
            vec![(
                0,
                String::from(mount.trim_start_matches("../").trim_matches('/')),
                0,
            )]
        };
        let mut seen_dirs = BTreeSet::new();
        let mut seen_files = BTreeSet::new();
        let mut matching = BTreeMap::new();
        while let Some((node, parent, depth)) = pending.pop() {
            if depth > 64 || node >= nd || !seen_dirs.insert(node) {
                return Err(Error::new("directory_tree", 4 + node.min(nd) * 16));
            }
            let raw = &dirs[node * 16..][..16];
            let parts = words(raw);
            let [name, child, sibling, mut file] = parts;
            let here = if name == NIL {
                parent.clone()
            } else {
                format!("{parent}/{}", component(&strings, name)?)
            };
            if child != NIL {
                pending.push((child, here.clone(), depth + 1))
            }
            if sibling != NIL {
                pending.push((sibling, parent, depth))
            }
            while file != NIL {
                if file >= nf || !seen_files.insert(file) {
                    return Err(Error::new("directory_file", file.min(nf) * 12));
                }
                let raw = &files[file * 12..][..12];
                let [name, next, chunk] = words(raw);
                let path = format!("{here}/{}", component(&strings, name)?)
                    .trim_start_matches('/')
                    .to_ascii_lowercase();
                if wanted.contains(&path)
                    && (chunk >= self.ids.len() / 12 || matching.insert(path, chunk).is_some())
                {
                    return Err(Error::new("directory_chunk", file * 12));
                }
                file = next;
            }
        }
        Ok(matching)
    }
    pub fn bulk(&self, package: usize) -> Option<usize> {
        let package = self.ids.get(package.checked_mul(12)?..)?.get(..12)?;
        self.ids
            .as_chunks::<12>()
            .0
            .iter()
            .position(|b| b[..11] == package[..11] && b[11] == 2)
    }
    pub fn read_chunk(&self, toc: &Path, idx: usize) -> Result<Vec<u8>> {
        let at = idx.checked_mul(10).ok_or(Error::new("chunk", 0))?;
        let bytes = self
            .offsets
            .get(at..)
            .and_then(|s| s.get(..10))
            .ok_or(Error::new("chunk", at))?;
        let offset = be(&bytes[..5]);
        let len = be(&bytes[5..]);
        if len == 0 || len > CONTENT_LIMIT as u64 {
            return Err(Error::new("chunk_size", at));
        }
        let first = offset / self.block_size;
        let last = (offset + len - 1) / self.block_size;
        if last - first > 128 {
            return Err(Error::new("block_count", at));
        }
        let mut out = Vec::with_capacity(len as usize);
        for idx in first..=last {
            let at = idx as usize * 12;
            let b = self
                .blocks
                .get(at..)
                .and_then(|s| s.get(..12))
                .ok_or(Error::new("block", at))?;
            let physical = le(&b[..5]);
            let packed = le(&b[5..8]) as usize;
            let size = le(&b[8..11]) as usize;
            if size as u64 > self.block_size || size == 0 {
                return Err(Error::new("block_size", at));
            }
            let part = physical.checked_div(self.partition).unwrap_or(0);
            let local = physical.checked_rem(self.partition).unwrap_or(physical);
            let path = if part == 0 {
                toc.with_extension("ucas")
            } else {
                let stem = toc
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or(Error::new("filename", 0))?;
                toc.with_file_name(format!("{stem}_s{part}.ucas"))
            };
            let raw = region(&mut open(&path)?, local, packed, CONTENT_LIMIT)?;
            let method = usize::from(b[11]);
            let decoded = if method == 0 {
                if raw.len() != size {
                    return Err(Error::new("raw_size", at));
                }
                raw
            } else {
                if self.method_len == 0 {
                    return Err(Error::new("method", at));
                }
                let name = self
                    .methods
                    .get((method - 1) * self.method_len..method * self.method_len)
                    .ok_or(Error::new("method", at))?;
                decode(
                    name.split(|&b| b == 0).next().unwrap_or_default(),
                    &raw,
                    size,
                    at,
                )?
            };
            let start = if idx == first {
                (offset % self.block_size) as usize
            } else {
                0
            };
            let end = if idx == last {
                ((offset + len - 1) % self.block_size + 1) as usize
            } else {
                self.block_size as usize
            };
            out.extend_from_slice(
                decoded
                    .get(start..end)
                    .ok_or(Error::new("block_range", at))?,
            );
        }
        Ok(out)
    }
}
fn words<const N: usize>(s: &[u8]) -> [usize; N] {
    std::array::from_fn(|i| le(&s[i * 4..i * 4 + 4]) as usize)
}
fn component(strings: &[String], idx: usize) -> Result<&str> {
    strings
        .get(idx)
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "." && *s != ".." && !s.contains(['/', '\\', ':', '\0']))
        .ok_or(Error::new("directory_name", idx))
}
pub fn decode(method: &[u8], raw: &[u8], size: usize, offset: usize) -> Result<Vec<u8>> {
    let bad = || Error::new("compression_data", offset);
    if method.eq_ignore_ascii_case(b"oodle") {
        let mut dst = vec![0; size];
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            oozextract::Extractor::new().read_from_slice(raw, &mut dst)
        }))
        .ok()
        .and_then(std::result::Result::ok);
        if ok != Some(size) {
            return Err(bad());
        }
        Ok(dst)
    } else if method.eq_ignore_ascii_case(b"zlib") {
        let mut out = Vec::with_capacity(size);
        flate2::read::ZlibDecoder::new(raw)
            .take(size as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| bad())?;
        if out.len() != size {
            return Err(bad());
        }
        Ok(out)
    } else {
        Err(Error::new("compression_unsupported", offset))
    }
}
pub fn bytes(p: &Path) -> Result<Vec<u8>> {
    let mut file = open(p)?;
    let n = file
        .metadata()
        .map_err(|_| Error::new("metadata", 0))?
        .len();
    region(
        &mut file,
        0,
        usize::try_from(n).unwrap_or(usize::MAX),
        INDEX_LIMIT,
    )
}
