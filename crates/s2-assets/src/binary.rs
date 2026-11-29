use crate::{Error, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
pub(crate) struct Reader<'a> {
    pub data: &'a [u8],
    pub at: usize,
}
impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or(Error::new("bounds", self.at))?;
        let out = self
            .data
            .get(self.at..end)
            .ok_or(Error::new("truncated", self.at))?;
        self.at = end;
        Ok(out)
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(le(self.take(4)?) as u32)
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(le(self.take(8)?))
    }
    pub fn table(&mut self, count: usize, width: usize) -> Result<&'a [u8]> {
        self.take(
            count
                .checked_mul(width)
                .ok_or(Error::new("bounds", self.at))?,
        )
    }
    pub fn string(&mut self) -> Result<String> {
        let at = self.at;
        let count = self.u32()? as i32;
        if count == 0 {
            return Ok(String::new());
        }
        let n = count.unsigned_abs() as usize;
        if n > 4096 {
            return Err(Error::new("string_limit", at));
        }
        if count < 0 {
            let bytes = self
                .take(n * 2)?
                .strip_suffix(&[0, 0])
                .ok_or(Error::new("string", at))?;
            return String::from_utf16(
                &bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>(),
            )
            .map_err(|_| Error::new("string", at));
        }
        let bytes = self
            .take(n)?
            .strip_suffix(&[0])
            .ok_or(Error::new("string", at))?;
        String::from_utf8(bytes.to_vec()).map_err(|_| Error::new("string", at))
    }
}
pub(crate) fn le(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |v, &n| (v << 8) | u64::from(n))
}
pub(crate) fn be(b: &[u8]) -> u64 {
    b.iter().fold(0, |v, &n| (v << 8) | u64::from(n))
}
pub(crate) fn region(file: &mut File, at: u64, n: usize, limit: usize) -> Result<Vec<u8>> {
    let err = || Error::new("read", at as usize);
    if n > limit
        || at
            .checked_add(n as u64)
            .is_none_or(|end| file.metadata().map_or(true, |m| end > m.len()))
    {
        return Err(Error::new("range", at as usize));
    }
    file.seek(SeekFrom::Start(at)).map_err(|_| err())?;
    let mut b = vec![0; n];
    file.read_exact(&mut b).map_err(|_| err())?;
    Ok(b)
}
