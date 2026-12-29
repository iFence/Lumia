use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};
use lumia_core::{FolderNavigation, ImageSort, SortDirection};

use crate::app::LumiaApp;
use crate::browser_panel::BrowserSnapshot;
use crate::i18n::{tr, TextKey};
use crate::palette::Palette;
use crate::{FocusBrowserSearch, NextFolder, PreviousFolder, ToggleFavorite, BROWSER_PANEL_WIDTH};

/// Thin left-edge target that reveals an unpinned folder browser.
const BROWSER_HOVER_REVEAL_WIDTH: f32 = 12.0;
/// Extra room past the panel edge so the browser does not collapse on the border.
const BROWSER_HOVER_HOLD_MARGIN: f32 = 16.0;

impl LumiaApp {
    pub(crate) fn previous_folder(
        &mut self,
        _: &PreviousFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_viewer_blocked() {
            self.navigate_folder_history(-1, window, cx);
        }
    }

    pub(crate) fn next_folder(
        &mut self,
        _: &NextFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_viewer_blocked() {
            self.navigate_folder_history(1, window, cx);
        }
    }

    pub(crate) fn toggle_current_favorite(
        &mut self,
        _: &ToggleFavorite,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_viewer_blocked() || self.comparison_active() {
            return;
        }
        let Some(path) = self.image_path().map(Path::to_path_buf) else {
            return;
        };
        self.toggle_favorite(path, cx);
        self.focus_viewer(window, cx);
    }

    pub(crate) fn focus_browser_search_action(
        &mut self,
        _: &FocusBrowserSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_browser_search(window, cx);
    }

    pub(crate) fn folder_browser_pinned(&self) -> bool {
        self.settings.show_folder_browser
    }

    pub(crate) fn folder_browser_visible(&self) -> bool {
        self.folder_browser_pinned() || self.ui.folder_browser_hover_open
    }

    pub(crate) fn update_folder_browser_hover(&mut self, pointer_x: f32) -> bool {
        let hover_open = !self.is_viewer_blocked()
            && should_keep_folder_browser_hover_open(
                self.folder_browser_pinned(),
                self.ui.folder_browser_hover_open,
                pointer_x,
            );
        if self.ui.folder_browser_hover_open == hover_open {
            return false;
        }
        self.ui.folder_browser_hover_open = hover_open;
        true
    }

    pub(crate) fn toggle_folder_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.show_folder_browser = !self.settings.show_folder_browser;
        self.ui.folder_browser_hover_open = false;
        let _ = crate::persistence::save_settings(&self.settings);
        self.sync_browser_panel(cx);
        window.refresh();
        cx.notify();
    }

    pub(crate) fn open_browser_image(
        &mut self,
        path: PathBuf,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.comparison_active() {
            self.close_comparison(cx);
        }
        if self.image_path() != Some(path.as_path()) {
            self.load_image(path, window, cx);
        }
    }

    pub(crate) fn refresh_folder_browser(&mut self, cx: &mut Context<Self>) {
        let Some(current_path) = self.image_path().map(Path::to_path_buf) else {
            return;
        };
        let expected_parent = current_path.parent().map(Path::to_path_buf);
        let scan_generation = self.begin_folder_scan(cx);
        cx.spawn(async move |this, cx| {
            let scan_path = current_path;
            let catalog = cx
                .background_executor()
                .spawn(async move { FolderNavigation::scan(&scan_path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .image_path()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    != expected_parent
                {
                    return;
                }
                this.finish_folder_scan(scan_generation, catalog, cx);
            });
        })
        .detach();
    }

    pub(crate) fn begin_folder_scan(&mut self, cx: &mut Context<Self>) -> u64 {
        let generation = self.browser_state.begin_scan();
        self.sync_browser_panel(cx);
        cx.notify();
        generation
    }

    pub(crate) fn finish_folder_scan(
        &mut self,
        generation: u64,
        result: std::io::Result<FolderNavigation>,
        cx: &mut Context<Self>,
    ) {
        let error = result.as_ref().err().map(|error| {
            format!(
                "{}: {error}",
                tr(self.settings.language, TextKey::FolderScanFailed)
            )
        });
        if !self.browser_state.finish_scan(generation, error) {
            return;
        }
        if let Ok(catalog) = result {
            self.browser_catalog = catalog;
            self.rebuild_navigation();
        }
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn rebuild_navigation(&mut self) {
        let sorted = self.browser_catalog.sorted_by(
            self.settings.browser_sort,
            self.settings.browser_sort_direction,
        );
        let filtered = sorted.filtered(
            &self.browser_state.query,
            self.browser_state.extension_filter.as_deref(),
        );
        self.navigation = if self.settings.browser_favorites_only {
            filtered.retain_paths(|path| self.settings.favorite_paths.contains(path))
        } else {
            filtered
        };
    }

    pub(crate) fn sync_browser_panel(&mut self, cx: &mut Context<Self>) {
        let current_path = self.image_path().map(Path::to_path_buf);
        let snapshot = BrowserSnapshot {
            entries: self.navigation.entries().to_vec(),
            total_entries: self.browser_catalog.len(),
            current_path,
            favorites: self.settings.favorite_paths.iter().cloned().collect(),
            available_extensions: self.browser_catalog.available_extensions(),
            query: self.browser_state.query.clone(),
            extension_filter: self.browser_state.extension_filter.clone(),
            sort: self.settings.browser_sort,
            direction: self.settings.browser_sort_direction,
            favorites_only: self.settings.browser_favorites_only,
            can_go_back: self.browser_state.history.can_go_back(),
            can_go_forward: self.browser_state.history.can_go_forward(),
            scanning: self.browser_state.scanning,
            scan_error: self.browser_state.scan_error.clone(),
            language: self.settings.language,
            palette: Palette::dark(self.settings.theme_accent),
        };
        self.browser.update(cx, |panel, cx| {
            panel.set_snapshot(snapshot, cx);
        });
    }

    pub(crate) fn set_browser_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.browser_state.query == query {
            return;
        }
        self.browser_state.query = query;
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn set_browser_extension_filter(
        &mut self,
        extension: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let extension = extension
            .map(|extension| extension.trim_start_matches('.').to_ascii_lowercase())
            .filter(|extension| !extension.is_empty());
        if self.browser_state.extension_filter == extension {
            return;
        }
        self.browser_state.extension_filter = extension;
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn clear_browser_filters(&mut self, cx: &mut Context<Self>) {
        if !self.browser_state.clear_filters() {
            return;
        }
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn navigate_folder_history(
        &mut self,
        step: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.comparison_active() {
            return;
        }
        let target = if step < 0 {
            self.browser_state.history.back()
        } else {
            self.browser_state.history.forward()
        };
        if let Some(path) = target {
            self.load_image_from_history(path, Some(window), cx);
        }
    }

    pub(crate) fn focus_browser_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comparison_active() || self.is_viewer_blocked() {
            return;
        }
        self.ui.folder_browser_hover_open = true;
        self.sync_browser_panel(cx);
        self.browser
            .update(cx, |panel, cx| panel.focus_search(window, cx));
        cx.notify();
    }

    pub(crate) fn reopen_last_folder(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self
            .settings
            .last_folder
            .clone()
            .filter(|folder| folder.is_dir())
        else {
            return;
        };
        let sort = self.settings.browser_sort;
        let direction = self.settings.browser_sort_direction;
        let generation = self.browser_state.begin_last_folder_open();
        let window_handle = window.map(|window| window.window_handle());
        let focus_handle = self.focus_handle.clone();
        cx.spawn(async move |this, cx| {
            let scanned = cx
                .background_executor()
                .spawn(async move { FolderNavigation::scan_directory(&folder, sort, direction) })
                .await;
            let _ = this.update(cx, |this, cx| match scanned {
                Ok(navigation) => {
                    if !this.browser_state.is_current_last_folder_open(generation) {
                        return;
                    }
                    if let Some(path) = navigation.entries().first() {
                        if this.comparison_active() {
                            this.close_comparison(cx);
                        }
                        this.load_image(path.path().to_path_buf(), None, cx);
                        if let Some(window_handle) = window_handle {
                            let _ = window_handle.update(cx, |_, window, cx| {
                                window.focus(&focus_handle, cx);
                            });
                        }
                    } else {
                        this.ui.error_message =
                            Some(tr(this.settings.language, TextKey::FolderBrowserEmpty).into());
                        cx.notify();
                    }
                }
                Err(error) => {
                    if !this.browser_state.is_current_last_folder_open(generation) {
                        return;
                    }
                    this.ui.error_message = Some(format!(
                        "{}: {error}",
                        tr(this.settings.language, TextKey::FolderScanFailed)
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn toggle_favorite(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.settings.favorite_paths.remove(&path) {
            self.settings.favorite_paths.insert(path);
        }
        let _ = crate::persistence::save_settings(&self.settings);
        if self.settings.browser_favorites_only {
            self.rebuild_navigation();
        }
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn is_favorite(&self, path: &Path) -> bool {
        self.settings.favorite_paths.contains(path)
    }

    pub(crate) fn set_browser_favorites_only(
        &mut self,
        favorites_only: bool,
        cx: &mut Context<Self>,
    ) {
        if self.settings.browser_favorites_only == favorites_only {
            return;
        }
        self.settings.browser_favorites_only = favorites_only;
        let _ = crate::persistence::save_settings(&self.settings);
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn set_browser_sort(&mut self, sort: ImageSort, cx: &mut Context<Self>) {
        self.settings.browser_sort = sort;
        let _ = crate::persistence::save_settings(&self.settings);
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn toggle_browser_sort_direction(&mut self, cx: &mut Context<Self>) {
        self.settings.browser_sort_direction = match self.settings.browser_sort_direction {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        };
        let _ = crate::persistence::save_settings(&self.settings);
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn remove_from_navigation(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.browser_catalog.remove(path);
        self.navigation.remove(path);
        self.browser_state.history.remove(path);
        self.settings.favorite_paths.remove(path);
        let _ = crate::persistence::save_settings(&self.settings);
        self.sync_browser_panel(cx);
    }

    pub(crate) fn render_folder_browser(&self, palette: Palette) -> gpui_kit::AnyElement {
        use gpui_kit::{div, px, rgb, InteractiveElement, IntoElement, ParentElement, Styled};

        if !self.folder_browser_visible() {
            return div().into_any_element();
        }
        let panel = div()
            .w(px(BROWSER_PANEL_WIDTH))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .border_r_1()
            .border_color(rgb(palette.border))
            .child(self.browser.clone());
        if self.folder_browser_pinned() {
            panel.into_any_element()
        } else {
            // The hover browser floats over the viewer. Occlude the image
            // beneath it and terminate wheel bubbling so scrolling the file
            // list cannot zoom the image behind the panel.
            panel
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .into_any_element()
        }
    }
}

fn should_keep_folder_browser_hover_open(
    pinned: bool,
    currently_open: bool,
    pointer_x: f32,
) -> bool {
    if pinned {
        return false;
    }
    if currently_open {
        pointer_x <= BROWSER_PANEL_WIDTH + BROWSER_HOVER_HOLD_MARGIN
    } else {
        pointer_x <= BROWSER_HOVER_REVEAL_WIDTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpinned_browser_reveals_at_left_edge_and_hides_after_leaving() {
        assert!(!should_keep_folder_browser_hover_open(false, false, 13.0));
        assert!(should_keep_folder_browser_hover_open(false, false, 12.0));
        assert!(should_keep_folder_browser_hover_open(
            false,
            true,
            BROWSER_PANEL_WIDTH + BROWSER_HOVER_HOLD_MARGIN
        ));
        assert!(!should_keep_folder_browser_hover_open(
            false,
            true,
            BROWSER_PANEL_WIDTH + BROWSER_HOVER_HOLD_MARGIN + 1.0
        ));
    }

    #[test]
    fn pinned_browser_does_not_use_hover_state() {
        assert!(!should_keep_folder_browser_hover_open(true, true, 0.0));
    }
}
