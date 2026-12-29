use std::path::{Path, PathBuf};

use gpui_kit::{ClipboardItem, Context, Window};
use lumia_core::{FitMode, ViewportState};

use crate::app::LumiaApp;
use crate::i18n::{tr, TextKey};
use crate::load_state::PreparedImage;
use crate::{
    DeleteImage, APP_TITLE, BROWSER_PANEL_WIDTH, EDIT_PANEL_WIDTH, PLUGIN_PANEL_WIDTH,
    STATUS_BAR_HEIGHT,
};
use crate::{NextImage, PreviousImage};

impl LumiaApp {
    pub(crate) fn current_image_index(&self) -> Option<usize> {
        self.navigation.current_index(self.image_path()?)
    }

    pub(crate) fn current_image_position(&self) -> Option<(usize, usize)> {
        self.current_image_index()
            .map(|index| (index + 1, self.sibling_count()))
    }

    pub(crate) fn sibling_count(&self) -> usize {
        self.navigation.len()
    }

    /// Step the images on screen. While comparing, this advances whichever
    /// panes are in scope, so keyboard actions, the status-bar buttons and the
    /// slideshow all get the same behaviour from one place.
    pub(crate) fn navigate_image(
        &mut self,
        step: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.comparison_active() {
            self.navigate_comparison(step, window, cx);
            return;
        }
        self.navigate_current_image(step, window, cx);
    }

    /// Step the left pane, or the only pane outside comparison mode.
    pub(crate) fn navigate_current_image(
        &mut self,
        step: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if step != 0 {
            self.navigation_direction = step.signum();
        }
        let Some(path) = self
            .image_path()
            .and_then(|current| self.navigation.step_path(current, step))
            .map(Path::to_path_buf)
        else {
            return;
        };
        if self.image_path() != Some(path.as_path()) {
            self.load_image(path, Some(window), cx);
        }
    }

    pub(crate) fn next_image(
        &mut self,
        _: &NextImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_viewer_blocked() {
            return;
        }
        self.navigate_image(1, window, cx);
        cx.notify();
    }

    pub(crate) fn previous_image(
        &mut self,
        _: &PreviousImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_viewer_blocked() {
            return;
        }
        self.navigate_image(-1, window, cx);
        cx.notify();
    }

    pub(crate) fn load_first_supported_drop(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let supported: Vec<PathBuf> = self
            .ui
            .pending_drop_paths
            .iter()
            .filter(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(lumia_core::is_supported_image_extension)
            })
            .cloned()
            .collect();
        match supported.split_first() {
            Some((first, rest)) => {
                self.load_image(first.clone(), Some(window), cx);
                match rest.first() {
                    // Dropping two images at once opens them side by side.
                    Some(second) => self.start_comparison(second.clone(), cx),
                    // A single image drop exits an active comparison.
                    None if self.comparison.is_some() => self.close_comparison(cx),
                    None => {}
                }
            }
            None => {
                self.ui.error_message =
                    Some("No supported image found in dropped files".to_string())
            }
        }
        self.ui.pending_drop_paths.clear();
    }

    pub(crate) fn image_path(&self) -> Option<&Path> {
        self.viewer.image_path()
    }

    pub(crate) fn image_name(&self) -> String {
        self.image_path()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("No image")
            .to_string()
    }

    pub(crate) fn copy_file_path(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.image_path() {
            let text = path.to_string_lossy().to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.ui.context_menu_position = None;
        cx.notify();
    }

    pub(crate) fn copy_exif_info(&mut self, cx: &mut Context<Self>) {
        let text = self.exif_only_lines(self.settings.language).join("\n");
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.ui.context_menu_position = None;
        cx.notify();
    }

    pub(crate) fn open_file_location(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.image_path() {
            let _ = crate::shell::open_file_location(path);
        }
        self.ui.context_menu_position = None;
        cx.notify();
    }

    pub(crate) fn delete_current_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.image_path().map(Path::to_path_buf) else {
            self.ui.context_menu_position = None;
            cx.notify();
            return;
        };
        // Pick the sibling to show before removing the deleted file.
        let next = self.navigation.step_path(&path, 1).map(Path::to_path_buf);
        if let Err(_error) = crate::shell::delete_file_to_trash(&path) {
            self.ui.error_message =
                Some(tr(self.settings.language, TextKey::DeleteFailed).to_string());
            self.ui.context_menu_position = None;
            cx.notify();
            return;
        }
        self.remove_from_navigation(&path, cx);
        self.ui.context_menu_position = None;
        if self.navigation.is_empty() {
            self.clear_current_image(window, cx);
        } else if let Some(next) = next {
            self.load_image(next, Some(window), cx);
        } else {
            self.clear_current_image(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn delete_current_image_action(
        &mut self,
        _: &DeleteImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_viewer_blocked() || self.comparison_active() {
            return;
        }
        self.delete_current_image(window, cx);
    }

    fn clear_current_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_plugin_session(cx);
        self.close_edit_session(false, cx);
        self.cancel_preview_preloads();
        self.browser_state.cancel_scan();
        self.annotations.reset();
        self.large_image.reset();
        let retired_tiles = self.large_image.drain_retired_tiles().collect::<Vec<_>>();
        for image in retired_tiles {
            cx.drop_image(image.render_image(), Some(window));
        }
        self.loads.begin_current_load();
        self.loads.clear_display_images();
        self.release_retired_images(Some(window), cx);
        self.viewer.clear();
        self.ui.error_message = None;
        self.ui.show_zoom_menu = false;
        self.ui.is_panning = false;
        self.ui.is_overview_panning = false;
        self.ui.context_menu_position = None;
        self.ui.last_mouse_position = None;
        self.ui.show_image_info = false;
        self.sync_browser_panel(cx);
        self.sync_window_title(window);
        cx.notify();
    }

    pub(crate) fn current_window_title(&self) -> String {
        let Some(_) = self.image_path() else {
            return APP_TITLE.to_string();
        };
        format_image_title(&self.image_name(), self.current_image_position())
    }

    pub(crate) fn sync_window_title(&mut self, window: &mut Window) {
        let title = self.current_window_title();
        if self.window_title != title {
            self.window_title = title;
            window.set_window_title(&self.window_title);
        }
    }

    pub(crate) fn scaled_image_size(&self, window: &Window) -> Option<(f32, f32)> {
        let (image_width, image_height) = self.displayed_source_dimensions()?;
        let scale = self.image_display_scale(window)?;
        Some((image_width as f32 * scale, image_height as f32 * scale))
    }

    /// Apply a fit reset deferred by `ViewerSession::replace_document`.
    ///
    /// Navigation must not re-scale the outgoing image, which stays on screen
    /// until the incoming one is decoded, so the reset is parked until the
    /// displayed image genuinely changes. Consuming the flag makes this a
    /// no-op on every later call, so animation frames are safe.
    pub(crate) fn apply_deferred_viewport_reset(&mut self) {
        if self.viewer.take_pending_fit_reset() {
            self.viewer.viewport_mut().reset_fit();
        }
    }

    /// Make a decoded image the visible one.
    ///
    /// Every path that puts a newly decoded image on screen goes through
    /// here, which makes it the one place the deferred reset can be applied.
    pub(crate) fn install_current_image(&mut self, generation: u64, image: PreparedImage) -> bool {
        if !self.loads.set_current_image(generation, image) {
            return false;
        }
        // The bitmap on screen just changed, so any cached resample of the
        // previous one is now stale.
        self.display_resample.invalidate();
        self.apply_deferred_viewport_reset();
        true
    }

    /// Drop the displayed images, applying any deferred fit reset with them.
    pub(crate) fn clear_displayed_images(&mut self) {
        self.loads.clear_display_images();
        self.apply_deferred_viewport_reset();
    }

    pub(crate) fn image_display_scale(&self, window: &Window) -> Option<f32> {
        let (image_width, image_height) = self.displayed_source_dimensions()?;
        let (available_width, available_height) = self.viewer_available_size(window);
        Some(display_scale(
            image_width,
            image_height,
            available_width,
            available_height,
            self.viewer.viewport(),
        ))
    }

    pub(crate) fn displayed_source_dimensions(&self) -> Option<(u32, u32)> {
        if self.loads.is_transitioning() {
            self.loads
                .display_source_dimensions(self.viewer.rotation_quarter_turns())
        } else {
            self.viewer.display_dimensions()
        }
    }
    pub(crate) fn viewer_available_size(&self, window: &Window) -> (f32, f32) {
        let viewport_size = window.viewport_size();
        let mut panel_width = if self.editing.mode.is_some() {
            EDIT_PANEL_WIDTH
        } else if self.plugins.active.is_some() {
            PLUGIN_PANEL_WIDTH
        } else {
            0.0
        };
        if self.folder_browser_pinned() {
            panel_width += BROWSER_PANEL_WIDTH;
        }
        available_viewer_size(
            f32::from(viewport_size.width),
            f32::from(viewport_size.height),
            panel_width,
            self.ui.status_bar_locked,
        )
    }
}

fn available_viewer_size(
    viewport_width: f32,
    viewport_height: f32,
    panel_width: f32,
    status_bar_locked: bool,
) -> (f32, f32) {
    let status_bar_height = if status_bar_locked {
        STATUS_BAR_HEIGHT
    } else {
        0.0
    };
    (
        (viewport_width - panel_width).max(1.0),
        (viewport_height - status_bar_height).max(1.0),
    )
}

fn display_scale(
    image_width: u32,
    image_height: u32,
    available_width: f32,
    available_height: f32,
    viewport: &ViewportState,
) -> f32 {
    let image_width = image_width as f32;
    let image_height = image_height as f32;
    match viewport.fit_mode {
        FitMode::ActualSize => viewport.zoom,
        FitMode::FitToWindow => (available_width / image_width)
            .min(available_height / image_height)
            .min(1.0),
        FitMode::FitWidth => (available_width / image_width).min(1.0),
    }
}

fn format_image_title(image_name: &str, position: Option<(usize, usize)>) -> String {
    match position {
        Some((current, total)) => format!("[{current}/{total}] {image_name}"),
        None => image_name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_scale_distinguishes_fit_and_actual_size() {
        let mut viewport = ViewportState::default();
        assert_eq!(display_scale(2000, 1000, 1000.0, 800.0, &viewport), 0.5);

        viewport.reset_actual_size();
        assert_eq!(display_scale(2000, 1000, 1000.0, 800.0, &viewport), 1.0);
    }

    #[test]
    fn locked_status_bar_reserves_viewer_height() {
        assert_eq!(
            available_viewer_size(1200.0, 800.0, 0.0, false),
            (1200.0, 800.0)
        );
        assert_eq!(
            available_viewer_size(1200.0, 800.0, EDIT_PANEL_WIDTH, true),
            (880.0, 764.0)
        );
    }

    #[test]
    fn image_title_prefixes_the_folder_position() {
        assert_eq!(
            format_image_title("photo.jpg", Some((3, 12))),
            "[3/12] photo.jpg"
        );
        assert_eq!(format_image_title("photo.jpg", None), "photo.jpg");
    }
}
