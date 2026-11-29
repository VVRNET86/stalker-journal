#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const LIMIT: usize = 64 * 1024 * 1024;
#[derive(Debug, Error)]
#[error("{kind:?} at byte {offset}")]
pub struct Error {
    pub kind: Kind,
    pub offset: usize,
}
#[derive(Debug, PartialEq)]
pub enum Kind {
    Truncated,
    Magic,
    Limit,
    Encoding,
    Tag,
    Payload,
}
#[derive(Debug, Serialize)]
pub struct Header {
    pub version: u32,
    pub engine: Option<[u16; 3]>,
    pub class: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Parsed {
    pub header: Header,
    pub snapshot: Option<Snapshot>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub playthrough: String,
    pub slot: String,
    pub items: Vec<Item>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub context: Context,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Context {
    Inventory,
    Equipped,
    Stash,
}
impl Context {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Inventory => "inventory",
            Self::Equipped => "equipped",
            Self::Stash => "stash",
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn err(&self, kind: Kind) -> Error {
        Error {
            kind,
            offset: self.pos,
        }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| self.err(Kind::Limit))?;
        let bytes = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| self.err(Kind::Truncated))?;
        self.pos = end;
        Ok(bytes)
    }
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?
            .try_into()
            .map_err(|_| self.err(Kind::Truncated))
    }
    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.bytes()?))
    }
    fn string(&mut self) -> Result<String, Error> {
        let n = i32::from_le_bytes(self.bytes()?);
        if n == 0 {
            return Ok(String::new());
        }
        if n.unsigned_abs() > 1_048_576 {
            return Err(self.err(Kind::Limit));
        }
        let offset = self.pos;
        let invalid = || Error {
            kind: Kind::Encoding,
            offset,
        };
        if n > 0 {
            let b = self
                .take(n as usize)?
                .strip_suffix(&[0])
                .ok_or_else(invalid)?;
            return std::str::from_utf8(b)
                .map(str::to_owned)
                .map_err(|_| invalid());
        }
        let b = self
            .take(n.unsigned_abs() as usize * 2)?
            .strip_suffix(&[0, 0])
            .ok_or_else(invalid)?;
        char::decode_utf16(b.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes))
            .collect::<Result<String, _>>()
            .map_err(|_| invalid())
    }
}
pub fn parse(data: &[u8]) -> Result<Parsed, Error> {
    let mut r = Reader { data, pos: 0 };
    if data.len() > LIMIT {
        return Err(r.err(Kind::Limit));
    }
    if r.take(4)? != b"GVAS" {
        return Err(Error {
            kind: Kind::Magic,
            offset: 0,
        });
    }
    let version = r.u32()?;
    let mut header = Header {
        version,
        engine: None,
        class: None,
    };
    if !matches!(version, 2 | 3) {
        return Ok(Parsed {
            header,
            snapshot: None,
        });
    }
    r.u32()?;
    if version == 3 {
        r.u32()?;
    }
    header.engine = Some([r.u16()?, r.u16()?, r.u16()?]);
    r.u32()?;
    r.string()?;
    if r.u32()? != 3 {
        return Ok(Parsed {
            header,
            snapshot: None,
        });
    }
    let count = r.u32()?;
    if count > 65536 {
        return Err(r.err(Kind::Limit));
    }
    r.take(count as usize * 20)?;
    header.class = Some(r.string()?);
    let snapshot = if version == 3 && header.class.as_deref() == Some("JournalSimulation") {
        parse_simulation_v1(&mut r)?
    } else {
        None
    };
    Ok(Parsed { header, snapshot })
}
fn parse_simulation_v1(r: &mut Reader<'_>) -> Result<Option<Snapshot>, Error> {
    if r.string()? != "SnapshotV1" || r.string()? != "StrProperty" {
        return Ok(None);
    }
    let size = r.u32()? as usize;
    if r.u32()? != 0 || r.take(1)? != [0] {
        return Err(r.err(Kind::Tag));
    }
    let start = r.pos;
    let value = r.string()?;
    if r.pos - start != size
        || r.string()? != "None"
        || r.take(4)? != [0; 4]
        || r.pos != r.data.len()
    {
        return Err(r.err(Kind::Tag));
    }
    let data: Snapshot = serde_json::from_str(&value).map_err(|_| Error {
        offset: start,
        kind: Kind::Payload,
    })?;
    if data.playthrough.is_empty() || data.playthrough.len() > 128 || data.items.len() > 4096 {
        return Err(Error {
            offset: start,
            kind: Kind::Payload,
        });
    }
    Ok(Some(data))
}

#[derive(Serialize, Debug)]
pub struct PackedReport {
    pub decoded_size: usize,
    pub marker: u32,
    pub sections: Vec<String>,
    pub identifiers: Vec<String>,
}
/// Inspect only the wrapper and length-prefixed identifiers supported by sample 01.
pub fn inspect_packed(input: &[u8]) -> Result<PackedReport, Error> {
    let mut r = Reader {
        data: input,
        pos: 0,
    };
    if input.len() > LIMIT {
        return Err(r.err(Kind::Limit));
    }
    let size = r.u32()? as usize;
    if r.take(2)? != [0x8c, 6] {
        return Err(Error {
            offset: 4,
            kind: Kind::Magic,
        });
    }
    if !(4..=LIMIT).contains(&size) {
        return Err(Error {
            offset: 0,
            kind: Kind::Limit,
        });
    }
    let mut out = vec![0; size];
    let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        oozextract::Extractor::new().read_from_slice(&input[4..], &mut out)
    }))
    .ok()
    .and_then(Result::ok);
    if written != Some(size) {
        return Err(Error {
            offset: 4,
            kind: Kind::Payload,
        });
    }
    let mut data = Reader { data: &out, pos: 0 };
    let marker = data.u32()?;
    let mut report = PackedReport {
        decoded_size: size,
        marker,
        sections: Vec::new(),
        identifiers: Vec::new(),
    };
    if marker != 190 {
        return Ok(report);
    }
    let mut ids = std::collections::BTreeSet::new();
    for (at, byte) in out.iter().enumerate().skip(2) {
        if !matches!(byte, b's' | b'A' | b'C' | b'E' | b'F' | b'G') {
            continue;
        }
        let len = u16::from_le_bytes([out[at - 2], out[at - 1]]) as usize;
        if !(8..=160).contains(&len) {
            continue;
        }
        let Some(name) = out.get(at..at + len) else {
            continue;
        };
        let section = name.strip_prefix(b"struct F");
        let artifact = name.get(1..).and_then(|n| n.strip_prefix(b"Artifact"));
        if let Some(tail) = section.or(artifact)
            && !tail.is_empty()
            && tail.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        {
            let value = String::from_utf8_lossy(name).into_owned();
            if section.is_some() && report.sections.len() < 256 {
                report.sections.push(value)
            } else if artifact.is_some() && ids.len() < 4096 {
                ids.insert(value);
            }
        }
    }
    report.identifiers = ids.into_iter().collect();
    Ok(report)
}
