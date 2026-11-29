use crate::{
    Error, Result,
    binary::{Reader, le},
};
type Decode = fn(&[u8], &mut [u8], usize);
const BULK_FORCE_INLINE: u64 = 1 << 6;
enum Format {
    Bc(usize, Decode),
    Bgra,
    Rgba,
}
impl Format {
    fn parse(p: &[u8]) -> Option<Self> {
        Some(match p {
            b"PF_DXT1" | b"DXT1" => Self::Bc(8, bcdec_rs::bc1),
            b"PF_DXT3" | b"DXT3" => Self::Bc(16, bcdec_rs::bc2),
            b"PF_DXT5" | b"DXT5" => Self::Bc(16, bcdec_rs::bc3),
            b"PF_BC7" => Self::Bc(16, bcdec_rs::bc7),
            b"PF_B8G8R8A8" => Self::Bgra,
            b"PF_R8G8B8A8" => Self::Rgba,
            _ => return None,
        })
    }
    fn size(&self, w: usize, h: usize) -> usize {
        match self {
            Self::Bc(n, _) => w.div_ceil(4) * h.div_ceil(4) * n,
            _ => w * h * 4,
        }
    }
    fn pixels(&self, data: &[u8], w: usize, h: usize) -> Vec<u8> {
        let Self::Bc(n, decode) = self else {
            let mut out = data.to_vec();
            if matches!(self, Self::Bgra) {
                for p in out.as_chunks_mut::<4>().0 {
                    p.swap(0, 2)
                }
            }
            return out;
        };
        let mut out = vec![0; w * h * 4];
        let cols = w.div_ceil(4);
        for (i, block) in data.chunks_exact(*n).enumerate() {
            let x = (i % cols) * 4;
            let y = (i / cols) * 4;
            let mut pixels = [0; 64];
            decode(block, &mut pixels, 16);
            for dy in 0..4.min(h - y) {
                let count = 4.min(w - x) * 4;
                let at = ((y + dy) * w + x) * 4;
                out[at..at + count].copy_from_slice(&pixels[dy * 16..][..count]);
            }
        }
        out
    }
}
fn dimensions(w: usize, h: usize, at: usize) -> Result<()> {
    if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
        Err(Error::new("texture_dimensions", at))
    } else {
        Ok(())
    }
}
fn png(w: usize, h: usize, bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(bytes))
        .map_err(|_| Error::new("encode", 0))?;
    Ok(out)
}
pub fn convert(data: &[u8], bulk: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut decoder = png::Decoder::new_with_limits(
            std::io::Cursor::new(data),
            png::Limits {
                bytes: 8 * 1024 * 1024,
            },
        );
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let error = || Error::new("png", 0);
        let mut rdr = decoder.read_info().map_err(|_| error())?;
        let (w, h) = (rdr.info().width as usize, rdr.info().height as usize);
        dimensions(w, h, 16)?;
        let mut b = vec![0; rdr.output_buffer_size().ok_or_else(error)?];
        let f = rdr.next_frame(&mut b).map_err(|_| error())?;
        let mut rgba = Vec::with_capacity(w * h * 4);
        let channels = f.color_type.samples();
        for p in b[..f.buffer_size()].chunks_exact(channels) {
            match p {
                [g] => rgba.extend([*g, *g, *g, 255]),
                [g, a] => rgba.extend([*g, *g, *g, *a]),
                [r, g, b] => rgba.extend([*r, *g, *b, 255]),
                [r, g, b, a] => rgba.extend([*r, *g, *b, *a]),
                _ => return Err(error()),
            }
        }
        return png(w, h, &rgba);
    }
    if data.starts_with(b"DDS ") {
        let hdr = data.get(..128).ok_or(Error::new("dds_header", 0))?;
        let w = le(&hdr[16..20]) as usize;
        let h = le(&hdr[12..16]) as usize;
        dimensions(w, h, 12)?;
        let fmt = Format::parse(&hdr[84..88]).ok_or(Error::new("dds_format", 84))?;
        let b = data
            .get(128..128 + fmt.size(w, h))
            .ok_or(Error::new("dds_payload", 128))?;
        return png(w, h, &fmt.pixels(b, w, h));
    }
    zen(data, bulk)
}
fn zen(data: &[u8], bulk: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let mut r = Reader::new(data);
    if r.u32()? != 0 {
        return Err(Error::new("zen_version", 0));
    }
    let header = r.u32()? as usize;
    if !(52..=data.len()).contains(&header) {
        return Err(Error::new("zen_header", 4));
    }
    r.take(16)?;
    let bulk_end = r.u32()? as usize;
    r.u32()?;
    let export = r.u32()? as usize;
    let bundles = r.u32()? as usize;
    if !(52..=export).contains(&bulk_end)
        || export.checked_add(72) != Some(bundles)
        || bundles > header
    {
        return Err(Error::new("zen_export_layout", 32));
    }
    r.at = 52;
    let n = r.u32()? as usize;
    let names = r.u32()? as usize;
    if r.u64()? != 0xc1640000 {
        return Err(Error::new("zen_names", 60));
    }
    r.table(n, 10)?;
    r.take(names)?;
    let a = r.at.next_multiple_of(8);
    let Some((map, size)) = [a, a + 8].into_iter().find_map(|at| {
        let size = usize::try_from(le(data.get(at..at + 8)?)).ok()?;
        (size % 32 == 0 && (at + 8).checked_add(size) == Some(bulk_end)).then_some((at + 8, size))
    }) else {
        return Err(Error::new("zen_bulk_map", a));
    };
    r.at = export;
    let start = header
        .checked_add(usize::try_from(r.u64()?).map_err(|_| Error::new("zen_export_range", export))?)
        .ok_or(Error::new("zen_export_range", export))?;
    let len = usize::try_from(r.u64()?).map_err(|_| Error::new("zen_export_range", export))?;
    let end = start
        .checked_add(len)
        .ok_or(Error::new("zen_export_range", export))?;
    let p = data
        .get(start..end)
        .ok_or(Error::new("zen_export_range", export))?;
    for (i, window) in p.windows(3).enumerate().take(4096).skip(16) {
        if window != b"PF_" {
            continue;
        }
        let chars = le(&p[i - 4..i]) as usize;
        let Some(format) = p
            .get(i..i.saturating_add(chars))
            .and_then(|s| s.strip_suffix(&[0]))
            .and_then(Format::parse)
        else {
            continue;
        };
        let w = le(&p[i - 16..i - 12]) as usize;
        let h = le(&p[i - 12..i - 8]) as usize;
        dimensions(w, h, start + i)?;
        let Some(mips) = p.get(i + chars..i + chars + 8) else {
            continue;
        };
        let first = le(&mips[..4]);
        let count = le(&mips[4..]);
        if first > 10 || !(1..=16).contains(&count) {
            continue;
        }
        let w = (w >> first).max(1);
        let h = (h >> first).max(1);
        let want = format.size(w, h);
        let inline = i + chars + 8;
        let storage;
        let pixels = if size == 0 {
            // Only accept a complete inline chain followed by the exact export boundary.
            let end_size = (first..first + count)
                .enumerate()
                .take_while(|(j, _)| *j == 0 || w >> (*j - 1) > 1 || h >> (*j - 1) > 1)
                .map(|(j, _)| format.size((w >> j).max(1), (h >> j).max(1)))
                .sum::<usize>();
            if inline + end_size != p.len() {
                continue;
            }
            &p[inline..inline + want]
        } else {
            let offset = usize::try_from(le(&data[map..map + 8]))
                .map_err(|_| Error::new("zen_bulk_range", map))?;
            if le(&data[map + 16..map + 24]) != want as u64 {
                return Err(Error::new("zen_bulk_mip", map));
            }
            let end = offset
                .checked_add(want)
                .ok_or(Error::new("zen_bulk_range", map))?;
            let flags = le(&data[map + 24..map + 28]);
            let source = if flags & BULK_FORCE_INLINE != 0 {
                p
            } else {
                storage = bulk()?;
                &storage
            };
            source
                .get(offset..end)
                .ok_or(Error::new("zen_bulk_range", map))?
        };
        return png(w, h, &format.pixels(pixels, w, h));
    }
    Err(Error::new("texture_layout", start))
}
