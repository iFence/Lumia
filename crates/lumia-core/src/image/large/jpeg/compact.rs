//! One sample per DCT block for interleaved 8-bit progressive JFIF 4:2:0.
//! The general decoder reserves 64 i16 coefficients per block even when
//! decoding DC-only scans. Here one MCU takes six bytes, not 768.
use crate::{DecodeCancellation, DecodedImage};

mod color;
mod entropy;
#[cfg(test)]
mod tests;
use entropy::{Bits, Table};

pub(super) fn decode(
    bytes: &[u8],
    width: u32,
    height: u32,
    cancellation: &DecodeCancellation,
) -> Option<DecodedImage> {
    let w = width.div_ceil(8) as usize;
    let h = height.div_ceil(8) as usize;
    if w < 2 || h < 2 || w > 2048 || h > 2048 {
        return None;
    }
    let mut data = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut jfif = false;
    let mut frame = false;
    let mut quant = [0; 2];
    let mut tables = [None, None];
    let mut initial = None;
    let mut refinement = None;
    let mut shift = 0;
    while !data.starts_with(&[0xff, 0xd9]) {
        let &[0xff, marker, hi, lo] = data.first_chunk::<4>()? else {
            return None;
        };
        let length = usize::from(u16::from_be_bytes([hi, lo]));
        let payload = data.get(4..2 + length)?;
        data = data.get(2 + length..)?;
        match marker {
            0xe0 => jfif |= payload.starts_with(b"JFIF\0"),
            0xe1..=0xed | 0xef | 0xfe => {}
            0xc2 if !frame => {
                let [8, yh, yl, xh, xl, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1] = *payload else {
                    return None;
                };
                frame = u32::from(u16::from_be_bytes([xh, xl])) == width
                    && u32::from(u16::from_be_bytes([yh, yl])) == height;
            }
            0xdb if initial.is_none() => {
                let (chunks, tail) = payload.as_chunks::<65>();
                if !tail.is_empty() {
                    return None;
                }
                for chunk in chunks {
                    *quant.get_mut(usize::from(chunk[0]))? = chunk[1];
                }
            }
            0xc4 => {
                let mut rest = payload;
                while !rest.is_empty() {
                    let header = rest.first_chunk::<17>()?;
                    let size: usize = header[1..].iter().map(|&n| usize::from(n)).sum();
                    let symbols = rest.get(17..17 + size)?;
                    if header[0] < 2 && initial.is_none() {
                        tables[usize::from(header[0])] = Some(Table::new(&header[1..], symbols)?);
                    } else if !matches!(header[0], 0x10..=0x13) {
                        return None;
                    }
                    rest = &rest[17 + size..];
                }
            }
            0xda if frame && jfif => {
                let [3, 1, y, 2, cb, 3, cr, 0, 0, precision] = *payload else {
                    return None;
                };
                let scan = entropy::scan(&mut data)?;
                match precision {
                    0 | 1 if initial.is_none() && [y, cb, cr] == [0, 0x11, 0x11] => {
                        initial = Some(scan);
                        shift = precision;
                    }
                    0x10 if shift == 1 && refinement.is_none() => refinement = Some(scan),
                    _ => return None,
                }
            }
            // Restart intervals, Adobe transforms and other layouts use the
            // general decoder. Never approximate a different color space.
            _ => return None,
        }
    }
    if quant.contains(&0) || (shift == 1) != refinement.is_some() {
        return None;
    }
    let [y_table, chroma_table] = tables;
    let (y_table, chroma_table) = (y_table?, chroma_table?);
    let mut dc = Bits::new(initial?);
    let mut low = refinement.map(Bits::new);
    let cols = w.div_ceil(2);
    let rows = h.div_ceil(2);
    let mut blocks = Vec::with_capacity(cols * rows);
    let mut predictors = [0i32; 3];
    for _ in 0..rows {
        if cancellation.is_cancelled() {
            return None;
        }
        for _ in 0..cols {
            let mut block = [0; 6];
            for (dst, component) in block.iter_mut().zip([0, 0, 0, 0, 1, 2]) {
                let channel = usize::from(component != 0);
                let table = if channel == 0 {
                    &y_table
                } else {
                    &chroma_table
                };
                predictors[component] += dc.difference(table)?;
                let mut value = predictors[component] << shift;
                if let Some(ref mut low) = low {
                    value |= low.read(1)?;
                }
                if !(-2048..=2047).contains(&value) {
                    return None;
                }
                let sample = 128 + (value * i32::from(quant[channel])).div_euclid(8);
                *dst = sample.clamp(0, 255) as u8;
            }
            blocks.push(block);
        }
    }
    if !dc.finished() || low.is_some_and(|bits| !bits.finished()) {
        return None;
    }
    Some(DecodedImage {
        pixels_bgra8: color::render(&blocks, w, h, cancellation)?,
        width: w as u32,
        height: h as u32,
    })
}
