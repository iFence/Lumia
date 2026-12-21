use std::path::Path;

use image::ImageDecoder;

use super::{decode_heic, DecodeCancellation, DecodePolicy, DecodedImage, ImageLoadError};
use crate::settings::ResampleFilter;

pub fn decoded_image_from_rgba(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<DecodedImage, ImageLoadError> {
    decoded_image_from_rgba_with_cancellation(rgba, width, height, &DecodeCancellation::default())
}

/// Pixels between cancellation checks during channel conversion.
const CONVERSION_PIXELS_PER_CHECK: usize = 1 << 20;

/// Expand opaque RGB directly into display order in one pass.
pub(super) fn rgb_to_bgra(
    input: &[u8],
    cancellation: &DecodeCancellation,
) -> Result<Vec<u8>, ImageLoadError> {
    let (pixels, remainder) = input.as_chunks::<3>();
    if !remainder.is_empty() {
        return Err(invalid_buffer_length("RGB"));
    }
    let len = pixels
        .len()
        .checked_mul(4)
        .ok_or_else(|| invalid_buffer_length("RGB"))?;
    let mut output = vec![0_u8; len];
    for (sources, destinations) in pixels
        .chunks(CONVERSION_PIXELS_PER_CHECK)
        .zip(output.chunks_mut(CONVERSION_PIXELS_PER_CHECK * 4))
    {
        if cancellation.is_cancelled() {
            return Err(ImageLoadError::Cancelled);
        }
        for (&[r, g, b], dst) in sources.iter().zip(destinations.chunks_exact_mut(4)) {
            dst.copy_from_slice(&[b, g, r, 255]);
        }
    }
    Ok(output)
}

pub fn decoded_image_from_rgba_with_cancellation(
    mut rgba: Vec<u8>,
    width: u32,
    height: u32,
    cancellation: &DecodeCancellation,
) -> Result<DecodedImage, ImageLoadError> {
    let expected_len = pixel_buffer_len(width, height)?;
    if rgba.len() != expected_len {
        return Err(invalid_buffer_length("RGBA"));
    }
    for chunk in rgba.chunks_mut(CONVERSION_PIXELS_PER_CHECK * 4) {
        if cancellation.is_cancelled() {
            return Err(ImageLoadError::Cancelled);
        }
        for pixel in chunk.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    }
    Ok(DecodedImage {
        pixels_bgra8: rgba,
        width,
        height,
    })
}

pub fn load_decoded_image_from_path(
    path: impl AsRef<Path>,
) -> Result<DecodedImage, ImageLoadError> {
    load_decoded_image_from_path_with_policy(
        path,
        DecodePolicy {
            max_output_bytes: u64::MAX,
            max_alloc_bytes: 512 * 1024 * 1024,
        },
        &DecodeCancellation::default(),
    )
}

pub fn load_decoded_image_from_path_with_policy(
    path: impl AsRef<Path>,
    policy: DecodePolicy,
    cancellation: &DecodeCancellation,
) -> Result<DecodedImage, ImageLoadError> {
    let path = path.as_ref();
    if cancellation.is_cancelled() {
        return Err(ImageLoadError::Cancelled);
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or_else(|| ImageLoadError::MissingExtension(path.to_path_buf()))?;

    if extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif") {
        let file_bytes = std::fs::read(path).map_err(|source| ImageLoadError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if cancellation.is_cancelled() {
            return Err(ImageLoadError::Cancelled);
        }
        let decoded = decode_heic(&file_bytes)?;
        validate_output_size(decoded.width, decoded.height, policy.max_output_bytes)?;
        return Ok(decoded);
    }

    let mut reader = image::ImageReader::open(path)
        .map_err(|source| ImageLoadError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .with_guessed_format()
        .map_err(|source| ImageLoadError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(policy.max_alloc_bytes);
    reader.limits(limits.clone());
    let metadata_error = |source| ImageLoadError::Metadata {
        path: path.to_path_buf(),
        source,
    };
    // Validate the same decoder that will produce the pixels. In particular,
    // constructing a second JPEG decoder would read the entire file again.
    let mut decoder = reader.into_decoder().map_err(metadata_error)?;
    let (width, height) = decoder.dimensions();
    validate_output_size(width, height, policy.max_output_bytes)?;
    if cancellation.is_cancelled() {
        return Err(ImageLoadError::Cancelled);
    }
    // Preserve ImageReader::decode's accounting for the output buffer.
    limits
        .reserve(decoder.total_bytes())
        .map_err(metadata_error)?;
    decoder.set_limits(limits).map_err(metadata_error)?;
    let image = image::DynamicImage::from_decoder(decoder).map_err(metadata_error)?;
    if cancellation.is_cancelled() {
        return Err(ImageLoadError::Cancelled);
    }
    if let image::DynamicImage::ImageRgb8(rgb) = image {
        return Ok(DecodedImage {
            pixels_bgra8: rgb_to_bgra(rgb.as_raw(), cancellation)?,
            width,
            height,
        });
    }
    let rgba = image.into_rgba8();
    decoded_image_from_rgba_with_cancellation(rgba.into_raw(), width, height, cancellation)
}

fn validate_output_size(width: u32, height: u32, limit: u64) -> Result<(), ImageLoadError> {
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .unwrap_or(u64::MAX);
    if bytes > limit {
        Err(ImageLoadError::MemoryLimit { bytes, limit })
    } else {
        Ok(())
    }
}

pub fn rotate_decoded_image(
    decoded: &DecodedImage,
    quarter_turns: u8,
) -> Result<DecodedImage, ImageLoadError> {
    rotate_bgra8(
        &decoded.pixels_bgra8,
        decoded.width,
        decoded.height,
        quarter_turns,
    )
}

/// Resample a decoded image to `target_width` x `target_height` with the
/// given filter. Channel order is preserved byte-for-byte; only pixel
/// positions change.
pub fn resize_decoded_image(
    decoded: &DecodedImage,
    filter: ResampleFilter,
    target_width: u32,
    target_height: u32,
) -> Result<DecodedImage, ImageLoadError> {
    resize_bgra8(
        &decoded.pixels_bgra8,
        decoded.width,
        decoded.height,
        filter,
        target_width,
        target_height,
    )
}

pub(crate) fn resize_bgra8(
    pixels: &[u8],
    width: u32,
    height: u32,
    filter: ResampleFilter,
    target_width: u32,
    target_height: u32,
) -> Result<DecodedImage, ImageLoadError> {
    if target_width == 0 || target_height == 0 {
        return Err(invalid_buffer_length("target"));
    }
    let source_len = pixel_buffer_len(width, height)?;
    if pixels.len() != source_len {
        return Err(invalid_buffer_length("BGRA"));
    }
    let filter_type = match filter {
        ResampleFilter::NearestNeighbor => image::imageops::FilterType::Nearest,
        ResampleFilter::Bilinear => image::imageops::FilterType::Triangle,
        ResampleFilter::Lanczos => image::imageops::FilterType::Lanczos3,
    };
    let source = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, pixels)
        .ok_or_else(invalid_buffer_length_bgra)?;
    let resized = image::imageops::resize(&source, target_width, target_height, filter_type);
    Ok(DecodedImage {
        pixels_bgra8: resized.into_raw(),
        width: target_width,
        height: target_height,
    })
}

fn invalid_buffer_length_bgra() -> ImageLoadError {
    invalid_buffer_length("BGRA")
}

pub fn rotate_bgra8(
    source_bgra8: &[u8],
    source_width: u32,
    source_height: u32,
    quarter_turns: u8,
) -> Result<DecodedImage, ImageLoadError> {
    match quarter_turns % 4 {
        0 => Ok(DecodedImage {
            pixels_bgra8: source_bgra8.to_vec(),
            width: source_width,
            height: source_height,
        }),
        turns => {
            let source_len = pixel_buffer_len(source_width, source_height)?;
            if source_bgra8.len() != source_len {
                return Err(invalid_buffer_length("BGRA"));
            }

            let (width, height) = if turns % 2 == 1 {
                (source_height, source_width)
            } else {
                (source_width, source_height)
            };
            let mut pixels_bgra8 = vec![0; source_len];
            for source_y in 0..source_height {
                for source_x in 0..source_width {
                    let (target_x, target_y) = match turns {
                        1 => (source_height - 1 - source_y, source_x),
                        2 => (source_width - 1 - source_x, source_height - 1 - source_y),
                        3 => (source_y, source_width - 1 - source_x),
                        _ => unreachable!(),
                    };
                    let source_offset = ((source_y * source_width + source_x) * 4) as usize;
                    let target_offset = ((target_y * width + target_x) * 4) as usize;
                    pixels_bgra8[target_offset..target_offset + 4]
                        .copy_from_slice(&source_bgra8[source_offset..source_offset + 4]);
                }
            }
            Ok(DecodedImage {
                pixels_bgra8,
                width,
                height,
            })
        }
    }
}

fn pixel_buffer_len(width: u32, height: u32) -> Result<usize, ImageLoadError> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| ImageLoadError::HeifMetadata {
            path: "(memory)".into(),
            message: "pixel buffer size overflow".into(),
        })
}

fn invalid_buffer_length(layout: &str) -> ImageLoadError {
    ImageLoadError::HeifMetadata {
        path: "(memory)".into(),
        message: format!("{layout} pixel buffer has an unexpected length"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_conversion_swaps_red_and_blue() {
        let decoded = decoded_image_from_rgba(vec![1, 2, 3, 4], 1, 1).unwrap();
        assert_eq!(decoded.pixels_bgra8, [3, 2, 1, 4]);
    }

    #[test]
    fn rotation_preserves_bgra_pixels_and_dimensions() {
        let decoded = DecodedImage {
            pixels_bgra8: vec![1, 0, 0, 255, 2, 0, 0, 255],
            width: 2,
            height: 1,
        };
        let clockwise = rotate_decoded_image(&decoded, 1).unwrap();
        assert_eq!((clockwise.width, clockwise.height), (1, 2));
        assert_eq!(clockwise.pixels_bgra8, decoded.pixels_bgra8);

        let reversed = rotate_decoded_image(&decoded, 2).unwrap();
        assert_eq!(reversed.pixels_bgra8, [2, 0, 0, 255, 1, 0, 0, 255]);
    }

    #[test]
    fn output_size_policy_rejects_oversized_decode() {
        assert!(matches!(
            validate_output_size(2, 2, 15),
            Err(ImageLoadError::MemoryLimit {
                bytes: 16,
                limit: 15
            })
        ));
        assert!(validate_output_size(2, 2, 16).is_ok());
    }

    #[test]
    fn resize_preserves_channel_order_and_target_dimensions() {
        // Two horizontal pixels: red then blue (BGRA-named buffer, channels
        // must survive untouched).
        let decoded = DecodedImage {
            pixels_bgra8: vec![1, 2, 3, 255, 4, 5, 6, 255],
            width: 2,
            height: 1,
        };

        let resized =
            resize_decoded_image(&decoded, ResampleFilter::NearestNeighbor, 4, 2).unwrap();

        assert_eq!(resized.width, 4);
        assert_eq!(resized.height, 2);
        for pixel in resized.pixels_bgra8.chunks_exact(4) {
            assert!(
                pixel == [1, 2, 3, 255] || pixel == [4, 5, 6, 255],
                "unexpected pixel {pixel:?}"
            );
        }
    }

    #[test]
    fn resize_rejects_zero_targets_and_bad_buffers() {
        let decoded = DecodedImage {
            pixels_bgra8: vec![0; 8],
            width: 2,
            height: 1,
        };
        assert!(resize_decoded_image(&decoded, ResampleFilter::Lanczos, 0, 4).is_err());
        assert!(resize_decoded_image(&decoded, ResampleFilter::Lanczos, 4, 0).is_err());
        let short = DecodedImage {
            pixels_bgra8: vec![0; 4],
            width: 2,
            height: 1,
        };
        assert!(resize_decoded_image(&short, ResampleFilter::Bilinear, 4, 4).is_err());
    }
}
