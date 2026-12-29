use std::path::Path;

use lumia_core::AnimatedImageFormat;

use crate::large_image::should_decode_large_image;

pub(crate) const MAX_ANIMATION_FRAME_BYTES: u64 = 48 * 1024 * 1024;

/// Above this decoded size, a JPEG gets a fast DCT-scaled first pass before
/// its full decode. Below it the extra decode costs more than it saves.
pub(crate) const PROGRESSIVE_STATIC_MIN_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) fn is_heif_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif")
        })
}

pub(crate) fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// Medium JPEGs (too small to tile, big enough that full decode is
/// noticeable) display a scaled preview first, then swap in full quality.
pub(crate) fn should_use_progressive_static_decode(
    path: &Path,
    width: u32,
    height: u32,
    animation: Option<AnimatedImageFormat>,
) -> bool {
    if animation.is_some() {
        return false;
    }
    let is_jpeg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
        });
    if !is_jpeg {
        return false;
    }
    let decoded_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    decoded_bytes > PROGRESSIVE_STATIC_MIN_BYTES && !should_decode_large_image(path, width, height)
}

pub(crate) fn should_use_large_image_decode(
    path: &Path,
    width: u32,
    height: u32,
    animation: Option<AnimatedImageFormat>,
) -> bool {
    let decoded_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    if animation.is_some() {
        decoded_bytes > MAX_ANIMATION_FRAME_BYTES
    } else {
        should_decode_large_image(path, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progressive_static_covers_only_medium_jpegs() {
        assert!(should_use_progressive_static_decode(
            Path::new("photo.jpg"),
            2500,
            2000,
            None
        ));
        assert!(!should_use_progressive_static_decode(
            Path::new("icon.jpg"),
            800,
            600,
            None
        ));
        assert!(!should_use_progressive_static_decode(
            Path::new("photo.png"),
            2500,
            2000,
            None
        ));
        assert!(!should_use_progressive_static_decode(
            Path::new("photo.jpg"),
            2500,
            2000,
            Some(AnimatedImageFormat::Gif)
        ));
        assert!(!should_use_progressive_static_decode(
            Path::new("photo.jpg"),
            4032,
            3024,
            None
        ));
    }

    #[test]
    fn preview_policy_covers_common_photos_without_suppressing_animation() {
        assert!(should_use_large_image_decode(
            Path::new("photo.jpg"),
            4032,
            3024,
            None
        ));
        assert!(!should_use_large_image_decode(
            Path::new("clip.gif"),
            4032,
            3024,
            Some(AnimatedImageFormat::Gif)
        ));
        assert!(should_use_large_image_decode(
            Path::new("huge.gif"),
            5000,
            4000,
            Some(AnimatedImageFormat::Gif)
        ));
    }

    #[test]
    fn extension_helpers_are_case_insensitive() {
        assert!(is_heif_path(Path::new("photo.HEIC")));
        assert!(is_svg_path(Path::new("vector.SVG")));
        assert!(!is_svg_path(Path::new("vector.png")));
    }
}
