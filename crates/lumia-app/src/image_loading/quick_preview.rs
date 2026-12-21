use std::path::Path;

use gpui_kit::Context;
use lumia_core::{try_compact_jpeg_preview, DecodeCancellation, ImageDocument};

use super::LARGE_IMAGE_PREVIEW_EDGE;
use crate::{app::LumiaApp, large_image::should_decode_large_image, load_state::PreparedImage};

fn needs_quick_frame(path: &Path, width: u32, height: u32) -> bool {
    // Above this edge, the normal bounded preview already uses 1/8 scale.
    width.max(height) <= LARGE_IMAGE_PREVIEW_EDGE * 4
        && should_decode_large_image(path, width, height)
}

impl LumiaApp {
    /// Only compete for the first frame on a miss or an unfinished preload.
    /// The normal decode owns completion, metadata, the cache and tile demand.
    pub(super) fn show_quick_jpeg_while_waiting(
        &mut self,
        path: &Path,
        generation: u64,
        cancellation: &DecodeCancellation,
        dimensions: Option<(u32, u32)>,
        cx: &mut Context<Self>,
    ) {
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
            || dimensions.is_some_and(|(w, h)| !needs_quick_frame(path, w, h))
        {
            return;
        }
        let path = path.to_owned();
        let source = path.clone();
        let cancellation = cancellation.clone();
        cx.spawn(async move |this, cx| {
            let frame = cx
                .background_executor()
                .spawn(async move {
                    if cancellation.is_cancelled() {
                        return None;
                    }
                    // A promoted preload has not yet delivered its header.
                    let metadata = if dimensions.is_none() {
                        ImageDocument::probe_layout_from_path(&source)
                            .ok()?
                            .document
                            .metadata
                    } else {
                        None
                    };
                    let (width, height) =
                        dimensions.or_else(|| metadata.as_ref().map(|m| (m.width, m.height)))?;
                    if !needs_quick_frame(&source, width, height) {
                        return None;
                    }
                    let image = try_compact_jpeg_preview(&source, width, height, &cancellation)?;
                    Some((PreparedImage::from_decoded(image), metadata))
                })
                .await;
            let Some((image, metadata)) = frame else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if !this.loads.is_current(generation)
                    || !this.loads.is_decoding()
                    || this.image_path() != Some(path.as_path())
                    || this.viewer.rotation_quarter_turns() != 0
                    || (this.loads.current_image().is_some() && !this.loads.is_transitioning())
                {
                    return;
                }
                if let Some(metadata) = metadata {
                    this.loads
                        .set_source_dimensions(generation, Some((metadata.width, metadata.height)));
                    if let Some(document) = this.viewer.document_mut() {
                        document.metadata.get_or_insert(metadata);
                    }
                }
                this.install_current_image(generation, image);
                this.release_retired_images(None, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_small_images_and_already_eighth_scale_previews() {
        let path = Path::new("test.jpg");
        assert!(!needs_quick_frame(path, 1024, 768));
        assert!(needs_quick_frame(path, 6000, 4000));
        assert!(!needs_quick_frame(path, 10873, 7216));
    }
}
