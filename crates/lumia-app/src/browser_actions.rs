use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};
use lumia_core::{FolderNavigation, ImageSort, SortDirection};

use crate::app::LumiaApp;
use crate::palette::Palette;
use crate::BROWSER_PANEL_WIDTH;

/// Thin left-edge target that reveals an unpinned folder browser.
const BROWSER_HOVER_REVEAL_WIDTH: f32 = 12.0;
/// Extra room past the panel edge so the browser does not collapse on the border.
const BROWSER_HOVER_HOLD_MARGIN: f32 = 16.0;

impl LumiaApp {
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
        self.sync_browser_panel(cx);
    }

    pub(crate) fn refresh_folder_browser(&mut self, cx: &mut Context<Self>) {
        let Some(current_path) = self.image_path().map(Path::to_path_buf) else {
            return;
        };
        let expected_parent = current_path.parent().map(Path::to_path_buf);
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
                this.apply_navigation_catalog(catalog.unwrap_or_default(), cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn apply_navigation_catalog(
        &mut self,
        catalog: FolderNavigation,
        cx: &mut Context<Self>,
    ) {
        self.browser_catalog = catalog;
        self.rebuild_navigation();
        self.sync_browser_panel(cx);
    }

    pub(crate) fn rebuild_navigation(&mut self) {
        let sorted = self.browser_catalog.sorted_by(
            self.settings.browser_sort,
            self.settings.browser_sort_direction,
        );
        self.navigation = if self.settings.browser_favorites_only {
            sorted.retain_paths(|path| self.settings.favorite_paths.contains(path))
        } else {
            sorted
        };
    }

    pub(crate) fn sync_browser_panel(&mut self, cx: &mut Context<Self>) {
        let entries = self.navigation.entries().to_vec();
        let current_path = self.image_path().map(Path::to_path_buf);
        let favorites = self.settings.favorite_paths.iter().cloned().collect();
        let sort = self.settings.browser_sort;
        let direction = self.settings.browser_sort_direction;
        let favorites_only = self.settings.browser_favorites_only;
        let language = self.settings.language;
        let palette = Palette::dark(self.settings.theme_accent);
        self.browser.update(cx, |panel, cx| {
            panel.set_snapshot(
                &entries,
                current_path,
                favorites,
                sort,
                direction,
                favorites_only,
                language,
                palette,
                cx,
            );
        });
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
