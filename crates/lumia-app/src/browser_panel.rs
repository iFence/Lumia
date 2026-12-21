use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use gpui_kit::component::{v_virtual_list, Icon, IconName, VirtualListScrollHandle};
use gpui_kit::{
    div, px, rgb, size, AnyElement, Context, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Render, ScrollStrategy, Size, Styled, WeakEntity, Window,
};
use lumia_core::{AppSettings, ImageFileEntry, ImageSort, Language, SortDirection};

use crate::app::LumiaApp;
use crate::i18n::{tr, TextKey};
use crate::palette::Palette;
use crate::thumbnails::ThumbnailCache;

pub(crate) const ROW_HEIGHT: f32 = 76.0;

#[derive(Clone)]
pub(crate) struct BrowserEntry {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) size_bytes: u64,
    pub(crate) modified: Option<SystemTime>,
}

impl BrowserEntry {
    fn from_file(entry: &ImageFileEntry) -> Self {
        Self {
            path: entry.path().to_path_buf(),
            name: entry
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Image")
                .to_string(),
            size_bytes: entry.size_bytes(),
            modified: entry.modified(),
        }
    }
}

pub(crate) struct BrowserPanel {
    pub(crate) parent: WeakEntity<LumiaApp>,
    pub(crate) entries: Vec<BrowserEntry>,
    pub(crate) row_sizes: Rc<Vec<Size<Pixels>>>,
    pub(crate) current_path: Option<PathBuf>,
    pub(crate) folder_name: String,
    pub(crate) favorites: Vec<PathBuf>,
    pub(crate) sort: ImageSort,
    pub(crate) direction: SortDirection,
    pub(crate) favorites_only: bool,
    pub(crate) language: Language,
    pub(crate) palette: Palette,
    pub(crate) thumbnails: ThumbnailCache,
    pub(crate) scroll_handle: VirtualListScrollHandle,
}

impl BrowserPanel {
    pub(crate) fn new(settings: &AppSettings, palette: Palette) -> Self {
        Self {
            parent: WeakEntity::new_invalid(),
            entries: Vec::new(),
            row_sizes: Rc::new(Vec::new()),
            current_path: None,
            folder_name: String::new(),
            favorites: settings.favorite_paths.iter().cloned().collect(),
            sort: settings.browser_sort,
            direction: settings.browser_sort_direction,
            favorites_only: settings.browser_favorites_only,
            language: settings.language,
            palette,
            thumbnails: ThumbnailCache::default(),
            scroll_handle: VirtualListScrollHandle::new(),
        }
    }

    pub(crate) fn attach_parent(&mut self, parent: WeakEntity<LumiaApp>) {
        self.parent = parent;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_snapshot(
        &mut self,
        entries: &[ImageFileEntry],
        current_path: Option<PathBuf>,
        favorites: Vec<PathBuf>,
        sort: ImageSort,
        direction: SortDirection,
        favorites_only: bool,
        language: Language,
        palette: Palette,
        cx: &mut Context<Self>,
    ) {
        self.entries = entries
            .iter()
            .map(BrowserEntry::from_file)
            .collect::<Vec<_>>();
        self.row_sizes = Rc::new(
            self.entries
                .iter()
                .map(|_| size(px(1.0), px(ROW_HEIGHT)))
                .collect(),
        );
        self.favorites = favorites;
        self.sort = sort;
        self.direction = direction;
        self.favorites_only = favorites_only;
        self.language = language;
        self.palette = palette;
        self.set_current_path(current_path, cx);
    }

    /// Stepping within the folder only changes the selection, not the rows.
    pub(crate) fn set_current_path(
        &mut self,
        current_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let current_changed = self.current_path != current_path;
        self.current_path = current_path;
        self.folder_name = self
            .current_path
            .as_deref()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("Lumia")
            .to_string();
        if current_changed {
            if let Some(path) = self.current_path.as_deref() {
                if let Some(index) = self.entries.iter().position(|entry| entry.path == path) {
                    self.scroll_handle
                        .scroll_to_item(index, ScrollStrategy::Nearest);
                }
            }
        }
        cx.notify();
    }
}

impl Render for BrowserPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let count = self.entries.len();
        let empty_label = tr(
            self.language,
            if self.favorites_only {
                TextKey::FavoritesEmpty
            } else {
                TextKey::FolderBrowserEmpty
            },
        );

        div()
            .id("folder-browser")
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.panel_bg))
            .child(
                div()
                    .h(px(44.0))
                    .flex_none()
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::Folder)
                                    .size(px(16.0))
                                    .text_color(rgb(palette.muted_text)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.folder_name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(palette.muted_text))
                                    .child(format!("{count}")),
                            )
                            .child(
                                div()
                                    .id("browser-refresh")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(rgb(palette.button_hover)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            cx.stop_propagation();
                                            let parent = this.parent.clone();
                                            window.defer(cx, move |_, cx| {
                                                let _ = parent.update(cx, |app, cx| {
                                                    app.refresh_folder_browser(cx);
                                                });
                                            });
                                        }),
                                    )
                                    .child(
                                        Icon::new(IconName::RefreshCw)
                                            .size(px(14.0))
                                            .text_color(rgb(palette.muted_text)),
                                    ),
                            ),
                    ),
            )
            .child(self.render_controls(cx))
            .child(if self.entries.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px_5()
                    .text_sm()
                    .text_color(rgb(palette.muted_text))
                    .child(empty_label)
                    .into_any_element()
            } else {
                let view = cx.entity();
                let row_sizes = self.row_sizes.clone();
                v_virtual_list(
                    view,
                    "folder-browser-list",
                    row_sizes,
                    move |this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|index| this.render_row(index, cx))
                            .collect::<Vec<AnyElement>>()
                    },
                )
                .flex_1()
                .min_h_0()
                .track_scroll(&self.scroll_handle)
                .into_any_element()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use lumia_core::ThemeAccent;

    #[test]
    fn new_uses_persisted_browser_preferences() {
        let mut settings = AppSettings {
            language: Language::Chinese,
            browser_sort: ImageSort::Modified,
            browser_sort_direction: SortDirection::Descending,
            browser_favorites_only: true,
            ..Default::default()
        };
        settings.favorite_paths.insert(PathBuf::from("photo.jpg"));
        let palette = Palette::dark(ThemeAccent::Rose);

        let panel = BrowserPanel::new(&settings, palette);

        assert_eq!(panel.language, Language::Chinese);
        assert_eq!(panel.sort, ImageSort::Modified);
        assert_eq!(panel.direction, SortDirection::Descending);
        assert!(panel.favorites_only);
        assert_eq!(panel.favorites, vec![PathBuf::from("photo.jpg")]);
        assert_eq!(panel.palette.accent, palette.accent);
    }
}
