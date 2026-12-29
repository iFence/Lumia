use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use lumia_core::DecodeCancellation;

const THUMBNAIL_EDGE: u32 = 96;
const MAX_SOURCE_PIXELS: u64 = 120_000_000;
const MAX_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_CACHED_THUMBNAILS: usize = 96;
const MAX_IN_FLIGHT: usize = 2;

pub(crate) enum ThumbnailState {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

struct CacheEntry {
    state: ThumbnailState,
    last_used: u64,
    cancellation: Option<DecodeCancellation>,
}

#[derive(Default)]
pub(crate) struct ThumbnailCache {
    entries: HashMap<PathBuf, CacheEntry>,
    clock: u64,
}

impl ThumbnailCache {
    pub(crate) fn state(&mut self, path: &Path) -> Option<&ThumbnailState> {
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        let entry = self.entries.get_mut(path)?;
        entry.last_used = clock;
        Some(&entry.state)
    }

    pub(crate) fn begin_load(&mut self, path: &Path) -> Option<DecodeCancellation> {
        if self.entries.contains_key(path) {
            return None;
        }
        // Completion notifies the panel. Let the next render request the
        // remaining visible rows instead of queuing a whole folder of decodes.
        if self
            .entries
            .values()
            .filter(|entry| matches!(entry.state, ThumbnailState::Loading))
            .take(MAX_IN_FLIGHT)
            .count()
            == MAX_IN_FLIGHT
        {
            return None;
        }
        let cancellation = DecodeCancellation::default();
        self.clock = self.clock.wrapping_add(1);
        self.entries.insert(
            path.to_path_buf(),
            CacheEntry {
                state: ThumbnailState::Loading,
                last_used: self.clock,
                cancellation: Some(cancellation.clone()),
            },
        );
        Some(cancellation)
    }

    pub(crate) fn finish(
        &mut self,
        path: &Path,
        image: Option<Arc<RenderImage>>,
    ) -> Vec<Arc<RenderImage>> {
        let Some(entry) = self.entries.get_mut(path) else {
            return image.into_iter().collect();
        };
        self.clock = self.clock.wrapping_add(1);
        entry.last_used = self.clock;
        entry.cancellation = None;
        entry.state = image
            .map(ThumbnailState::Ready)
            .unwrap_or(ThumbnailState::Failed);
        self.evict()
    }

    fn evict(&mut self) -> Vec<Arc<RenderImage>> {
        let mut dropped = Vec::new();
        while self.entries.len() > MAX_CACHED_THUMBNAILS {
            let Some(path) = self
                .entries
                .iter()
                .filter(|(_, entry)| !matches!(entry.state, ThumbnailState::Loading))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&path) {
                if let ThumbnailState::Ready(image) = entry.state {
                    dropped.push(image);
                }
            }
        }
        dropped
    }

    /// Drop work and cached bitmaps from other folders. Running decoders that
    /// cannot be interrupted are cancelled at their next cooperative check,
    /// and their late results are rejected because the cache entry is gone.
    pub(crate) fn retain_directory(&mut self, directory: Option<&Path>) -> Vec<Arc<RenderImage>> {
        let mut removed_paths = Vec::new();
        for path in self.entries.keys() {
            if path.parent() != directory {
                removed_paths.push(path.clone());
            }
        }
        let mut dropped = Vec::new();
        for path in removed_paths {
            if let Some(entry) = self.entries.remove(&path) {
                if let Some(cancellation) = entry.cancellation {
                    cancellation.cancel();
                }
                if let ThumbnailState::Ready(image) = entry.state {
                    dropped.push(image);
                }
            }
        }
        dropped
    }
}

pub(crate) fn load_thumbnail(path: &Path) -> Option<Arc<RenderImage>> {
    if is_extension(path, "svg") || is_extension(path, "svgz") {
        return None;
    }
    if is_extension(path, "heic") || is_extension(path, "heif") {
        return load_heif_thumbnail(path);
    }
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let jpeg = reader.format() == Some(image::ImageFormat::Jpeg);
    let (width, height) = if jpeg {
        let metadata = lumia_core::ImageDocument::probe_layout_from_path(path)
            .ok()?
            .document
            .metadata?;
        (metadata.width, metadata.height)
    } else {
        reader.into_dimensions().ok()?
    };
    if u64::from(width)
        .checked_mul(u64::from(height))
        .is_none_or(|pixels| pixels > MAX_SOURCE_PIXELS)
    {
        return None;
    }

    if jpeg && width.max(height) >= THUMBNAIL_EDGE * 8 {
        if let Some(preview) =
            lumia_core::try_compact_jpeg_preview(path, width, height, &Default::default())
        {
            // The preview is already BGRA; thumbnailing preserves channel order.
            let pixels = RgbaImage::from_raw(preview.width, preview.height, preview.pixels_bgra8)?;
            let thumbnail = image::DynamicImage::ImageRgba8(pixels)
                .thumbnail(THUMBNAIL_EDGE, THUMBNAIL_EDGE)
                .into_rgba8();
            return Some(Arc::new(RenderImage::new(vec![Frame::new(thumbnail)])));
        }
    }
    let decoded = image::open(path).ok()?;
    let thumbnail = decoded.thumbnail(THUMBNAIL_EDGE, THUMBNAIL_EDGE).to_rgba8();
    Some(rgba_thumbnail_to_render_image(thumbnail))
}

fn load_heif_thumbnail(path: &Path) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    let decoded = lumia_core::decode_heic_thumbnail(&bytes).ok()??;
    let mut pixels = decoded.pixels_bgra8;
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(decoded.width, decoded.height, pixels)?;
    let thumbnail = image::imageops::thumbnail(&image, THUMBNAIL_EDGE, THUMBNAIL_EDGE);
    Some(rgba_thumbnail_to_render_image(thumbnail))
}

/// GPUI's `RenderImage` stores pixels in BGRA order, while `image` produces
/// RGBA buffers. Convert at the boundary so channel order survives rendering.
fn rgba_thumbnail_to_render_image(mut rgba: RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(rgba)]))
}

fn is_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_deduplicates_in_flight_thumbnail_loads() {
        let mut cache = ThumbnailCache::default();
        let path = Path::new("photo.jpg");
        assert!(cache.begin_load(path).is_some());
        assert!(cache.begin_load(path).is_none());
        assert!(matches!(cache.state(path), Some(ThumbnailState::Loading)));
        assert!(cache.finish(path, None).is_empty());
        assert!(matches!(cache.state(path), Some(ThumbnailState::Failed)));
    }

    #[test]
    fn visible_rows_retry_after_a_thumbnail_slot_opens() {
        let mut cache = ThumbnailCache::default();
        assert!(cache.begin_load(Path::new("one.jpg")).is_some());
        assert!(cache.begin_load(Path::new("two.jpg")).is_some());
        assert!(cache.begin_load(Path::new("three.jpg")).is_none());
        cache.finish(Path::new("one.jpg"), None);
        assert!(cache.begin_load(Path::new("three.jpg")).is_some());
    }

    #[test]
    fn changing_folders_cancels_and_forgets_old_thumbnail_work() {
        let mut cache = ThumbnailCache::default();
        let old = cache.begin_load(Path::new("/old/photo.jpg")).unwrap();
        let kept = cache.begin_load(Path::new("/new/photo.jpg")).unwrap();

        cache.retain_directory(Some(Path::new("/new")));

        assert!(old.is_cancelled());
        assert!(!kept.is_cancelled());
        assert!(cache.state(Path::new("/old/photo.jpg")).is_none());
        assert!(cache.state(Path::new("/new/photo.jpg")).is_some());
    }

    #[test]
    fn common_raster_files_produce_a_decodable_thumbnail() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sample.png");
        RgbaImage::from_pixel(16, 8, image::Rgba([0, 0, 255, 255]))
            .save(&path)
            .unwrap();

        let thumbnail = load_thumbnail(&path).unwrap();
        assert!(thumbnail
            .as_bytes(0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[0] > 240 && pixel[2] < 16));
    }

    #[test]
    fn rgba_thumbnails_are_converted_to_gpui_bgra_order() {
        let rgba = RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 255]));

        let thumbnail = rgba_thumbnail_to_render_image(rgba);

        assert_eq!(thumbnail.as_bytes(0).unwrap(), &[30, 20, 10, 255]);
    }

    #[test]
    fn vector_sources_defer_to_the_renderer_instead_of_full_raster_decoding() {
        assert!(load_thumbnail(Path::new("icon.svg")).is_none());
        assert!(load_thumbnail(Path::new("icon.SVGZ")).is_none());
    }
}
