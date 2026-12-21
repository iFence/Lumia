mod compact;
mod dc;

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek},
    path::Path,
};

use jpeg_decoder::{CodingProcess, Decoder, PixelFormat};

use super::{decode::bounded_dimensions, LargeImageError};
use crate::{DecodeCancellation, DecodedImage};

// Check on buffer refills, not on the decoder's individual byte reads.
struct PreviewReader<'a, R> {
    input: R,
    cancellation: &'a DecodeCancellation,
}

impl<R: Read> Read for PreviewReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancellation.is_cancelled() {
            // read_exact retries Interrupted, so use a non-retryable error.
            return Err(io::Error::other("JPEG preview cancelled"));
        }
        self.input.read(buf)
    }
}

impl<R: Seek> Seek for PreviewReader<'_, R> {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.input.seek(pos)
    }
}

/// Try a low-memory 1/8 preview without ever falling back to full-frame
/// coefficient storage. `None` asks the caller to use its normal decode path.
pub fn try_compact_jpeg_preview(
    path: &Path,
    width: u32,
    height: u32,
    cancellation: &DecodeCancellation,
) -> Option<DecodedImage> {
    if cancellation.is_cancelled() || width.max(height) > 16384 {
        return None;
    }
    let input = PreviewReader {
        input: File::open(path).ok()?,
        cancellation,
    };
    let scans = dc::extract(BufReader::with_capacity(64 * 1024, input))?;
    compact::decode(&scans, width, height, cancellation)
}

pub(super) fn decode_jpeg_preview(
    input: impl Read + Seek,
    max_width: u32,
    max_height: u32,
    cancellation: &DecodeCancellation,
) -> Result<Option<DecodedImage>, LargeImageError> {
    if cancellation.is_cancelled() {
        return Err(LargeImageError::Cancelled);
    }

    let reader = PreviewReader {
        input,
        cancellation,
    };
    let mut stream = BufReader::with_capacity(64 * 1024, reader);
    let mut decoder = Decoder::new(&mut stream);
    decoder.read_info()?;
    let info = decoder.info().ok_or(LargeImageError::InvalidPixelData)?;
    let source_width = u32::from(info.width);
    let source_height = u32::from(info.height);
    let (request_width, request_height) =
        jpeg_scale_request(source_width, source_height, max_width, max_height)?;
    let (scaled_width, scaled_height) = decoder.scale(request_width, request_height)?;
    let max_buffer = usize::from(scaled_width)
        .checked_mul(usize::from(scaled_height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(LargeImageError::SizeOverflow)?;
    let eighth = jpeg_output_dimensions(source_width, source_height, 8);
    let decoded = if info.coding_process == CodingProcess::DctProgressive
        && (u32::from(scaled_width), u32::from(scaled_height)) == eighth
    {
        drop(decoder);
        stream.rewind()?;
        let scans = dc::extract(&mut stream);
        if let Some(preview) = scans
            .as_ref()
            .and_then(|bytes| compact::decode(bytes, source_width, source_height, cancellation))
        {
            return Ok(Some(preview));
        }
        let reduced = scans.and_then(|bytes| {
            if cancellation.is_cancelled() {
                return None;
            }
            let mut decoder = Decoder::new(BufReader::new(PreviewReader {
                input: bytes.as_slice(),
                cancellation,
            }));
            decoder.set_max_decoding_buffer_size(max_buffer);
            if decoder.scale(request_width, request_height).ok()? != (scaled_width, scaled_height) {
                return None;
            }
            decoder.decode().ok()
        });
        if cancellation.is_cancelled() {
            return Err(LargeImageError::Cancelled);
        }
        if let Some(pixels) = reduced {
            pixels
        } else {
            // Unusual scan organization: retry with all original scans.
            stream.rewind()?;
            let mut decoder = Decoder::new(&mut stream);
            decoder.set_max_decoding_buffer_size(max_buffer);
            decoder.scale(request_width, request_height)?;
            decoder.decode()?
        }
    } else {
        decoder.set_max_decoding_buffer_size(max_buffer);
        decoder.decode()?
    };
    if cancellation.is_cancelled() {
        return Err(LargeImageError::Cancelled);
    }
    let pixels_bgra8 = match info.pixel_format {
        PixelFormat::L8 => l8_to_bgra(&decoded, cancellation)?,
        PixelFormat::RGB24 => rgb_to_bgra(&decoded, cancellation)?,
        PixelFormat::CMYK32 => cmyk_to_bgra(&decoded, cancellation)?,
        PixelFormat::L16 => return Ok(None),
    };
    validate_output_len(
        &pixels_bgra8,
        u32::from(scaled_width),
        u32::from(scaled_height),
    )?;
    Ok(Some(DecodedImage {
        pixels_bgra8,
        width: u32::from(scaled_width),
        height: u32::from(scaled_height),
    }))
}

/// `jpeg-decoder` exposes only four DCT output sizes (1, 1/2, 1/4, and 1/8 of
/// each edge) and interprets the requested size as the minimum output size.
/// Pass a request just above the next smaller output so the decoder selects
/// the largest output that fits the caller's preview bounds.
fn jpeg_scale_request(
    width: u32,
    height: u32,
    max_width: u32,
    max_height: u32,
) -> Result<(u16, u16), LargeImageError> {
    let bounded = bounded_dimensions(width, height, max_width, max_height)?;
    let mut selected = None;
    for divisor in [1_u32, 2, 4, 8] {
        let scaled = jpeg_output_dimensions(width, height, divisor);
        if scaled.0 <= bounded.0 && scaled.1 <= bounded.1 {
            selected = Some(divisor);
            break;
        }
    }
    let divisor = selected.ok_or(LargeImageError::SizeOverflow)?;
    let previous = divisor.saturating_mul(2);
    let (previous_width, previous_height) = jpeg_output_dimensions(width, height, previous);
    let request_width = previous_width.saturating_add(1);
    let request_height = previous_height.saturating_add(1);
    Ok((
        u16::try_from(request_width).map_err(|_| LargeImageError::SizeOverflow)?,
        u16::try_from(request_height).map_err(|_| LargeImageError::SizeOverflow)?,
    ))
}

fn jpeg_output_dimensions(width: u32, height: u32, divisor: u32) -> (u32, u32) {
    (div_ceil(width, divisor), div_ceil(height, divisor))
}

fn div_ceil(value: u32, divisor: u32) -> u32 {
    value / divisor + u32::from(value % divisor != 0)
}

/// Pixels between cancellation checks in the per-pixel color conversions.
const CONVERSION_PIXELS_PER_CHECK: usize = 1 << 20;

fn l8_to_bgra(input: &[u8], cancellation: &DecodeCancellation) -> Result<Vec<u8>, LargeImageError> {
    let capacity = input
        .len()
        .checked_mul(4)
        .ok_or(LargeImageError::SizeOverflow)?;
    let mut output = vec![0_u8; capacity];
    for (input_chunk, output_chunk) in input
        .chunks(CONVERSION_PIXELS_PER_CHECK)
        .zip(output.chunks_mut(CONVERSION_PIXELS_PER_CHECK * 4))
    {
        if cancellation.is_cancelled() {
            return Err(LargeImageError::Cancelled);
        }
        for (&value, pixel) in input_chunk.iter().zip(output_chunk.chunks_exact_mut(4)) {
            pixel.copy_from_slice(&[value, value, value, 255]);
        }
    }
    Ok(output)
}

fn rgb_to_bgra(
    input: &[u8],
    cancellation: &DecodeCancellation,
) -> Result<Vec<u8>, LargeImageError> {
    crate::image::raster::rgb_to_bgra(input, cancellation).map_err(|error| match error {
        crate::ImageLoadError::Cancelled => LargeImageError::Cancelled,
        _ => LargeImageError::InvalidPixelData,
    })
}

fn cmyk_to_bgra(
    input: &[u8],
    cancellation: &DecodeCancellation,
) -> Result<Vec<u8>, LargeImageError> {
    let pixels = input
        .len()
        .checked_div(4)
        .filter(|pixels| pixels.saturating_mul(4) == input.len())
        .ok_or(LargeImageError::InvalidPixelData)?;
    let capacity = pixels.checked_mul(4).ok_or(LargeImageError::SizeOverflow)?;
    let mut output = vec![0_u8; capacity];
    for (input_chunk, output_chunk) in input
        .chunks(CONVERSION_PIXELS_PER_CHECK * 4)
        .zip(output.chunks_mut(CONVERSION_PIXELS_PER_CHECK * 4))
    {
        if cancellation.is_cancelled() {
            return Err(LargeImageError::Cancelled);
        }
        for (source, destination) in input_chunk
            .chunks_exact(4)
            .zip(output_chunk.chunks_exact_mut(4))
        {
            let key = 255_u16.saturating_sub(u16::from(source[3]));
            let red = ((255_u16.saturating_sub(u16::from(source[0]))) * key / 255) as u8;
            let green = ((255_u16.saturating_sub(u16::from(source[1]))) * key / 255) as u8;
            let blue = ((255_u16.saturating_sub(u16::from(source[2]))) * key / 255) as u8;
            destination.copy_from_slice(&[blue, green, red, 255]);
        }
    }
    Ok(output)
}

fn validate_output_len(pixels: &[u8], width: u32, height: u32) -> Result<(), LargeImageError> {
    let expected = usize::try_from(
        u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|value| value.checked_mul(4))
            .ok_or(LargeImageError::SizeOverflow)?,
    )
    .map_err(|_| LargeImageError::SizeOverflow)?;
    if pixels.len() != expected {
        return Err(LargeImageError::InvalidPixelData);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_reader_stops_before_the_next_refill() {
        let cancellation = DecodeCancellation::default();
        let mut reader = PreviewReader {
            input: &[1, 2][..],
            cancellation: &cancellation,
        };
        reader.read_exact(&mut [0]).unwrap();
        cancellation.cancel();
        assert_eq!(
            reader.read(&mut [0]).unwrap_err().kind(),
            io::ErrorKind::Other
        );
        assert_eq!(reader.input, &[2]);
    }

    #[test]
    fn color_conversions_output_bgra() {
        let cancellation = DecodeCancellation::default();
        assert_eq!(l8_to_bgra(&[17], &cancellation).unwrap(), [17, 17, 17, 255]);
        assert_eq!(
            rgb_to_bgra(&[10, 20, 30], &cancellation).unwrap(),
            [30, 20, 10, 255]
        );
        assert_eq!(
            cmyk_to_bgra(&[255, 0, 0, 255], &cancellation).unwrap(),
            [0, 0, 0, 255]
        );
    }

    #[test]
    fn malformed_color_buffers_are_rejected() {
        let cancellation = DecodeCancellation::default();
        assert!(matches!(
            rgb_to_bgra(&[1, 2], &cancellation),
            Err(LargeImageError::InvalidPixelData)
        ));
        assert!(matches!(
            cmyk_to_bgra(&[1, 2, 3], &cancellation),
            Err(LargeImageError::InvalidPixelData)
        ));
    }

    #[test]
    fn scale_request_selects_the_largest_supported_size_within_bounds() {
        assert_eq!(
            jpeg_scale_request(4032, 3024, 2048, 2048).unwrap(),
            (1009, 757)
        );
        assert_eq!(jpeg_scale_request(64, 32, 16, 16).unwrap(), (9, 5));
        assert_eq!(jpeg_output_dimensions(4032, 3024, 2), (2016, 1512));
    }
}
