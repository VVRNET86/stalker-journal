use crate::{
    CONTENT_LIMIT, Error, INDEX_LIMIT, Result,
    binary::{Reader, le, region},
    open,
};
use std::{collections::BTreeSet, fs::File, path::Path};
pub struct Pak {
    pub version: u32,
    pub encrypted: bool,
    pub offset: u64,
    pub len: usize,
    method_width: usize,
}
impl Pak {
    pub fn footer(f: &mut File) -> Result<Self> {
        let n = f.metadata().map_err(|_| Error::new("metadata", 0))?.len();
        let size = n.min(256) as usize;
        let tail = region(f, n - size as u64, size, 256)?;
        for (i, b) in tail.windows(44).enumerate().rev() {
            if le(&b[..4]) != 0x5a6f12e1 {
                continue;
            }
            let version = le(&b[4..8]) as u32;
            let extra = tail.len() - i - 44;
            if !match version {
                3..=7 => extra == 0,
                8 => matches!(extra, 128 | 160),
                9 => extra == 161,
                10 | 11 => extra == 160,
                _ => false,
            } {
                continue;
            }
            let offset = le(&b[8..16]);
            let len = le(&b[16..24]);
            let footer = n - size as u64 + i as u64;
            if offset.checked_add(len).is_none_or(|end| end > footer) {
                continue;
            }
            let encrypted = version >= 4 && i > 0 && tail[i - 1] != 0;
            return Ok(Self {
                version,
                encrypted,
                offset,
                len: len.try_into().unwrap_or(usize::MAX),
                method_width: if version == 8 && extra == 128 { 1 } else { 4 },
            });
        }
        Err(Error::new("pak_footer", (n - size as u64) as usize))
    }
    pub fn extract(
        &self,
        path: &Path,
        want: &BTreeSet<String>,
        mut icon: impl FnMut(String, Vec<u8>),
    ) -> Result<()> {
        if self.encrypted {
            return Err(Error::new("encrypted", self.offset as usize));
        }
        if self.version >= 9 {
            return Err(Error::new("pak_index_unsupported", self.offset as usize));
        }
        let mut f = open(path)?;
        let index = region(&mut f, self.offset, self.len, INDEX_LIMIT)?;
        let mut r = Reader::new(&index);
        let mount = r.string()?;
        let count = r.u32()? as usize;
        if count > 500_000 {
            return Err(Error::new("pak_count", r.at));
        }
        let mut resolved = BTreeSet::new();
        for _ in 0..count {
            let name = r.string()?;
            let full = format!(
                "{}/{}",
                mount.trim_start_matches("../").trim_matches('/'),
                name
            )
            .trim_start_matches('/')
            .to_ascii_lowercase();
            let at = r.at;
            let entry = self.entry(&mut r)?;
            if !want.contains(&full) {
                continue;
            }
            if entry.flags != 0
                || entry.method != 0
                || entry.len != entry.raw
                || entry.len > CONTENT_LIMIT as u64
            {
                return Err(Error::new(
                    "pak_entry_unsupported",
                    self.offset as usize + at,
                ));
            }
            let data = region(&mut f, entry.offset, r.at - at, CONTENT_LIMIT)?;
            let local = self.entry(&mut Reader::new(&data))?;
            if local.len != entry.len
                || local.raw != entry.raw
                || local.flags != 0
                || local.method != 0
            {
                return Err(Error::new("pak_entry_mismatch", entry.offset as usize));
            }
            if !resolved.insert(full.clone()) {
                return Err(Error::new("pak_duplicate", self.offset as usize + at));
            }
            icon(
                full,
                region(
                    &mut f,
                    entry.offset + (r.at - at) as u64,
                    entry.len as usize,
                    CONTENT_LIMIT,
                )?,
            );
        }
        Ok(())
    }
    fn entry(&self, r: &mut Reader<'_>) -> Result<Entry> {
        let offset = r.u64()?;
        let len = r.u64()?;
        let raw = r.u64()?;
        let method = le(r.take(self.method_width)?);
        r.take(20)?;
        if method != 0 {
            let n = r.u32()? as usize;
            r.table(n, 16)?;
        }
        let flags = r.take(1)?[0];
        r.u32()?;
        Ok(Entry {
            offset,
            len,
            raw,
            flags,
            method,
        })
    }
}
struct Entry {
    offset: u64,
    len: u64,
    raw: u64,
    flags: u8,
    method: u64,
}
