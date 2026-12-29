use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{v_virtual_list, Icon, IconName, VirtualListScrollHandle};
use gpui_kit::{
    div, px, rgb, size, AnyElement, App, AppContext, Context, Entity, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Render, ScrollStrategy,
    Size, Styled, Subscription, WeakEntity, Window,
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

pub(crate) struct BrowserSnapshot {
    pub(crate) entries: Vec<ImageFileEntry>,
    pub(crate) total_entries: usize,
    pub(crate) current_path: Option<PathBuf>,
    pub(crate) favorites: Vec<PathBuf>,
    pub(crate) available_extensions: Vec<String>,
    pub(crate) query: String,
    pub(crate) extension_filter: Option<String>,
    pub(crate) sort: ImageSort,
    pub(crate) direction: SortDirection,
    pub(crate) favorites_only: bool,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    pub(crate) scanning: bool,
    pub(crate) scan_error: Option<String>,
    pub(crate) language: Language,
    pub(crate) palette: Palette,
}

struct BrowserPreferences {
    favorites: Vec<PathBuf>,
    sort: ImageSort,
    direction: SortDirection,
    favorites_only: bool,
    language: Language,
    palette: Palette,
}

impl BrowserPreferences {
    fn from_settings(settings: &AppSettings, palette: Palette) -> Self {
        Self {
            favorites: settings.favorite_paths.iter().cloned().collect(),
            sort: settings.browser_sort,
            direction: settings.browser_sort_direction,
            favorites_only: settings.browser_favorites_only,
            language: settings.language,
            palette,
        }
    }
}

pub(crate) struct BrowserPanel {
    pub(crate) parent: WeakEntity<LumiaApp>,
    pub(crate) entries: Vec<BrowserEntry>,
    pub(crate) row_sizes: Rc<Vec<Size<Pixels>>>,
    pub(crate) current_path: Option<PathBuf>,
    current_directory: Option<PathBuf>,
    pub(crate) folder_name: String,
    pub(crate) favorites: Vec<PathBuf>,
    pub(crate) available_extensions: Vec<String>,
    pub(crate) total_entries: usize,
    pub(crate) search_query: String,
    pub(crate) extension_filter: Option<String>,
    pub(crate) sort: ImageSort,
    pub(crate) direction: SortDirection,
    pub(crate) favorites_only: bool,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    pub(crate) scanning: bool,
    pub(crate) scan_error: Option<String>,
    pub(crate) show_format_menu: bool,
    pub(crate) language: Language,
    placeholder_language: Language,
    pub(crate) palette: Palette,
    pub(crate) thumbnails: ThumbnailCache,
    pub(crate) scroll_handle: VirtualListScrollHandle,
    pub(crate) search_input: Entity<InputState>,
    _search_subscription: Subscription,
}

impl BrowserPanel {
    pub(crate) fn new(
        window: &mut Window,
        settings: &AppSettings,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = tr(settings.language, TextKey::SearchImagesPlaceholder);
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let search_subscription = cx.subscribe_in(&search_input, window, Self::handle_search_input);
        let preferences = BrowserPreferences::from_settings(settings, palette);
        Self {
            parent: WeakEntity::new_invalid(),
            entries: Vec::new(),
            row_sizes: Rc::new(Vec::new()),
            current_path: None,
            current_directory: None,
            folder_name: String::new(),
            favorites: preferences.favorites,
            available_extensions: Vec::new(),
            total_entries: 0,
            search_query: String::new(),
            extension_filter: None,
            sort: preferences.sort,
            direction: preferences.direction,
            favorites_only: preferences.favorites_only,
            can_go_back: false,
            can_go_forward: false,
            scanning: false,
            scan_error: None,
            show_format_menu: false,
            language: preferences.language,
            placeholder_language: preferences.language,
            palette: preferences.palette,
            thumbnails: ThumbnailCache::default(),
            scroll_handle: VirtualListScrollHandle::new(),
            search_input,
            _search_subscription: search_subscription,
        }
    }

    pub(crate) fn attach_parent(&mut self, parent: WeakEntity<LumiaApp>) {
        self.parent = parent;
    }

    pub(crate) fn set_snapshot(&mut self, snapshot: BrowserSnapshot, cx: &mut Context<Self>) {
        let directory = snapshot
            .current_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        if self.current_directory != directory {
            for dropped in self.thumbnails.retain_directory(directory.as_deref()) {
                cx.drop_image(dropped, None);
            }
            self.current_directory = directory;
            self.show_format_menu = false;
        }
        self.entries = snapshot
            .entries
            .iter()
            .map(BrowserEntry::from_file)
            .collect::<Vec<_>>();
        self.row_sizes = Rc::new(
            self.entries
                .iter()
                .map(|_| size(px(1.0), px(ROW_HEIGHT)))
                .collect(),
        );
        self.total_entries = snapshot.total_entries;
        self.favorites = snapshot.favorites;
        self.available_extensions = snapshot.available_extensions;
        self.search_query = snapshot.query;
        self.extension_filter = snapshot.extension_filter;
        self.sort = snapshot.sort;
        self.direction = snapshot.direction;
        self.favorites_only = snapshot.favorites_only;
        self.can_go_back = snapshot.can_go_back;
        self.can_go_forward = snapshot.can_go_forward;
        self.scanning = snapshot.scanning;
        self.scan_error = snapshot.scan_error;
        self.language = snapshot.language;
        self.palette = snapshot.palette;
        self.set_current_path(snapshot.current_path, cx);
    }

    fn handle_search_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let query = input.read(cx).value().to_string();
                if self.search_query == query {
                    return;
                }
                self.search_query = query.clone();
                let parent = self.parent.clone();
                window.defer(cx, move |_, cx| {
                    let _ = parent.update(cx, |app, cx| {
                        app.set_browser_query(query, cx);
                    });
                });
            }
            InputEvent::PressEnter {
                secondary: false, ..
            } => {
                let Some(path) = self.entries.first().map(|entry| entry.path.clone()) else {
                    return;
                };
                let parent = self.parent.clone();
                window.defer(cx, move |window, cx| {
                    let _ = parent.update(cx, |app, cx| {
                        app.open_browser_image(path.clone(), Some(window), cx);
                    });
                });
            }
            _ => {}
        }
    }

    pub(crate) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.focus_handle(cx).focus(window, cx);
    }

    pub(crate) fn search_has_focus(&self, window: &Window, cx: &App) -> bool {
        self.search_input
            .focus_handle(cx)
            .contains_focused(window, cx)
    }

    fn sync_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_query != self.search_input.read(cx).value() {
            let query = self.search_query.clone();
            self.search_input
                .update(cx, |input, cx| input.set_value(query, window, cx));
        }
        if self.placeholder_language != self.language {
            let placeholder = tr(self.language, TextKey::SearchImagesPlaceholder);
            self.search_input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx);
            });
            self.placeholder_language = self.language;
        }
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_search_input(window, cx);
        let palette = self.palette;
        let count = self.entries.len();
        let empty_label = tr(
            self.language,
            if self.search_query.trim().is_empty() && self.extension_filter.is_none() {
                if self.favorites_only {
                    TextKey::FavoritesEmpty
                } else {
                    TextKey::FolderBrowserEmpty
                }
            } else {
                TextKey::NoMatchingImages
            },
        );
        let displayed_count = if count == self.total_entries {
            count.to_string()
        } else {
            format!("{count}/{}", self.total_entries)
        };
        let filters_active =
            !self.search_query.trim().is_empty() || self.extension_filter.is_some();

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
                                    .child(displayed_count),
                            )
                            .children(self.scanning.then(|| {
                                Icon::new(IconName::RefreshCw)
                                    .size(px(14.0))
                                    .text_color(rgb(palette.accent))
                            }))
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
            .children(self.scan_error.as_ref().map(|error| {
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .text_xs()
                    .text_color(rgb(palette.error_text))
                    .child(error.clone())
            }))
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
                    .children(filters_active.then(|| {
                        div()
                            .id("browser-clear-empty-filters")
                            .mt_3()
                            .px_3()
                            .py_1()
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(palette.border))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(palette.text))
                            .hover(move |style| style.bg(rgb(palette.button_hover)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    let parent = this.parent.clone();
                                    window.defer(cx, move |_, cx| {
                                        let _ = parent.update(cx, |app, cx| {
                                            app.clear_browser_filters(cx);
                                        });
                                    });
                                }),
                            )
                            .child(tr(self.language, TextKey::ClearFilters))
                    }))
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

        let preferences = BrowserPreferences::from_settings(&settings, palette);

        assert_eq!(preferences.language, Language::Chinese);
        assert_eq!(preferences.sort, ImageSort::Modified);
        assert_eq!(preferences.direction, SortDirection::Descending);
        assert!(preferences.favorites_only);
        assert_eq!(preferences.favorites, vec![PathBuf::from("photo.jpg")]);
        assert_eq!(preferences.palette.accent, palette.accent);
    }
}
