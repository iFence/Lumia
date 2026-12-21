//! At 1/8 scale the IDCT produces one pixel per 8x8 block, using only
//! coefficient zero (DC). Progressive JPEG stores the remaining coefficients
//! in separate scans. Keep DC and its refinement scans; let jpeg-decoder
//! handle entropy coding, dequantization, upsampling and color as usual.
use std::io::{self, BufRead, Read};

// Bound temporary storage independently of the source file size. Fall back
// to the normal scaled decoder for unusual scan layouts or large metadata.
const MAX_RETAINED: usize = 2 * 1024 * 1024;

pub(super) fn extract(mut input: impl BufRead) -> Option<Vec<u8>> {
    let mut soi = [0; 2];
    input.read_exact(&mut soi).ok()?;
    if soi != [0xff, 0xd8] {
        return None;
    }
    let mut output = soi.to_vec();
    let mut marker = next_marker(&mut input)?;
    let mut components = 0;
    let mut low_bit = None;
    for _ in 0..256 {
        if marker == 0xd9 {
            if low_bit != Some(0) {
                return None;
            }
            output.extend([0xff, marker]);
            return Some(output);
        }
        // Only copy known length-prefixed segments. In particular, marker
        // bytes inside APP/EXIF payloads are not scan boundaries.
        if !matches!(
            marker,
            0xc2 | 0xc4 | 0xda | 0xdb | 0xdd | 0xe0..=0xef | 0xfe
        ) {
            return None;
        }
        let mut length = [0; 2];
        input.read_exact(&mut length).ok()?;
        let len = usize::from(u16::from_be_bytes(length));
        let start = output.len();
        if len < 2 || start + 2 + len > MAX_RETAINED {
            return None;
        }
        output.extend([0xff, marker, length[0], length[1]]);
        output.resize(start + 2 + len, 0);
        let payload = &mut output[start + 4..];
        input.read_exact(payload).ok()?;
        if marker == 0xc2 {
            if components != 0 {
                return None;
            }
            components = *payload.get(5)?;
        }
        if marker != 0xda {
            marker = next_marker(&mut input)?;
            continue;
        }

        let count = *payload.first()?;
        if count == 0 || payload.len() != 4 + 2 * usize::from(count) {
            return None;
        }
        let &[first, last, precision] = payload.last_chunk::<3>()?;
        let keep = first == 0;
        if keep {
            // Support interleaved DC scans with all components together.
            let (high, low) = (precision >> 4, precision & 15);
            if count != components
                || last != 0
                || high != low_bit.unwrap_or(0)
                || (low_bit.is_some() && high != low + 1)
            {
                return None;
            }
            low_bit = Some(low);
        } else {
            if count != 1 || first > last || last > 63 || low_bit.is_none() {
                return None;
            }
            output.truncate(start);
        }
        marker = scan_end(&mut input, &mut output, keep).ok()?;
    }
    None
}

fn next_marker(input: &mut impl Read) -> Option<u8> {
    let mut pair = [0; 2];
    input.read_exact(&mut pair).ok()?;
    (pair[0] == 0xff).then_some(pair[1])
}

fn scan_end(input: &mut impl BufRead, output: &mut Vec<u8>, keep: bool) -> io::Result<u8> {
    loop {
        if keep {
            let mut bounded = input.by_ref().take((MAX_RETAINED - output.len()) as u64);
            bounded.read_until(0xff, output)?;
            if output.len() == MAX_RETAINED || output.last() != Some(&0xff) {
                return Err(io::ErrorKind::InvalidData.into());
            }
        } else {
            input.skip_until(0xff)?;
        }
        let mut code = [0];
        input.read_exact(&mut code)?;
        match code[0] {
            // Stuffed 0xff or restart marker within the scan.
            0 | 0xd0..=0xd7 => {
                if keep {
                    output.push(code[0]);
                }
            }
            marker => {
                if keep {
                    output.pop();
                }
                return Ok(marker);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eighth_scale_matches_decoding_all_progressive_scans() {
        // One grayscale block, quantizer 8, DC=0 followed by refinement +1.
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        jpeg.extend([8; 64]);
        jpeg.extend([0xff, 0xc2, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        for table in [0, 0x10] {
            // Single-symbol Huffman tables: DC category zero and AC end-of-block.
            jpeg.extend([0xff, 0xc4, 0, 20, table, 1]);
            jpeg.extend([0; 16]);
        }
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 0, 1, 0x7f]);
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 1, 63, 0, 0x7f]);
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 0, 0x10, 0xff, 0, 0xff, 0xd9]);
        let reduced = extract(jpeg.as_slice()).unwrap();
        assert!(reduced.len() < jpeg.len());
        for input in [&jpeg, &reduced] {
            let mut decoder = jpeg_decoder::Decoder::new(input.as_slice());
            assert_eq!(decoder.scale(1, 1).unwrap(), (1, 1));
            assert_eq!(decoder.decode().unwrap(), [129]);
        }
    }

    #[test]
    fn preserves_dc_refinement_stuffing_and_restarts_but_not_ac() {
        let frame = [0xff, 0xd8, 0xff, 0xc2, 0, 8, 8, 0, 8, 0, 8, 1];
        let dc = [0xff, 0xda, 0, 8, 1, 1, 0, 0, 0, 1, 0xff, 0, 0xff, 0xd0, 4];
        let ac = [0xff, 0xda, 0, 8, 1, 1, 0, 1, 63, 0, 6, 0xff, 0, 7];
        let refinement = [0xff, 0xda, 0, 8, 1, 1, 0, 0, 0, 0x10, 8, 0xff, 0xd9];
        let input = [&frame[..], &dc, &ac, &refinement].concat();
        let expected = [&frame[..], &dc, &refinement].concat();
        assert_eq!(extract(&input[..]).unwrap(), expected);
        for end in 0..input.len() {
            assert!(extract(&input[..end]).is_none());
        }
        assert!(extract(&[&frame[..], &dc, &[0xff, 0xd9]].concat()[..]).is_none());
    }
}
