use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, Local};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::FocusableExt;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, img, px, rgb, AnyElement, Context, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, Styled, StyledImage,
};
use lumia_core::{ImageSort, SortDirection};

use crate::browser_panel::{BrowserPanel, ROW_HEIGHT};
use crate::i18n::{tr, TextKey};
use crate::palette::Palette;
use crate::thumbnails::{load_thumbnail, ThumbnailState};
use crate::util::format_file_size;

const THUMBNAIL_SIZE: f32 = 56.0;

#[derive(Clone, Copy)]
pub(crate) enum BrowserFilterAction {
    ShowAll,
    ShowFavorites,
}

impl BrowserPanel {
    pub(crate) fn request_thumbnail(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(cancellation) = self.thumbnails.begin_load(path) else {
            return;
        };
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let background_path = path.clone();
            let background_cancellation = cancellation.clone();
            let image = cx
                .background_executor()
                .spawn(async move {
                    (!background_cancellation.is_cancelled())
                        .then(|| load_thumbnail(&background_path))
                        .flatten()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if cancellation.is_cancelled() {
                    return;
                }
                for dropped in this.thumbnails.finish(&path, image) {
                    cx.drop_image(dropped, None);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_thumbnail(&mut self, path: &Path, cx: &mut Context<Self>) -> AnyElement {
        self.request_thumbnail(path, cx);
        let image = match self.thumbnails.state(path) {
            Some(ThumbnailState::Ready(image)) => image.clone(),
            Some(ThumbnailState::Failed) => {
                return div()
                    .w(px(THUMBNAIL_SIZE))
                    .h(px(THUMBNAIL_SIZE))
                    .flex_none()
                    .rounded_md()
                    .bg(rgb(self.palette.subtle_bg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .size(px(20.0))
                            .text_color(rgb(self.palette.error_text)),
                    )
                    .into_any_element();
            }
            _ => {
                if is_vector(path) {
                    return img(path.to_path_buf())
                        .w(px(THUMBNAIL_SIZE))
                        .h(px(THUMBNAIL_SIZE))
                        .flex_none()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element();
                }
                return div()
                    .w(px(THUMBNAIL_SIZE))
                    .h(px(THUMBNAIL_SIZE))
                    .flex_none()
                    .rounded_md()
                    .bg(rgb(self.palette.subtle_bg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(IconName::File)
                            .size(px(22.0))
                            .text_color(rgb(self.palette.muted_text)),
                    )
                    .into_any_element();
            }
        };
        img(image)
            .w(px(THUMBNAIL_SIZE))
            .h(px(THUMBNAIL_SIZE))
            .flex_none()
            .rounded_md()
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    }

    pub(crate) fn render_row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.entries.get(index).cloned() else {
            return div().into_any_element();
        };
        let selected = self.current_path.as_deref() == Some(entry.path.as_path());
        let favorite = self.favorites.iter().any(|path| path == &entry.path);
        let palette = self.palette;
        let thumbnail = self.render_thumbnail(&entry.path, cx);
        let metadata = format_metadata(entry.size_bytes, entry.modified);
        let select_path = entry.path.clone();
        let favorite_path = entry.path.clone();

        div()
            .id(format!("browser-row-{index}"))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(palette.border).opacity(0.45))
            .bg(rgb(if selected {
                palette.accent_soft
            } else {
                palette.panel_bg
            }))
            .hover(move |style| style.bg(rgb(palette.button_hover)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    let parent = this.parent.clone();
                    let path = select_path.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = parent.update(cx, |app, cx| {
                            app.open_browser_image(path.clone(), Some(window), cx);
                        });
                    });
                }),
            )
            .child(thumbnail)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(rgb(palette.text))
                            .child(entry.name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(palette.muted_text))
                            .child(metadata),
                    ),
            )
            .child(
                div()
                    .id(format!("browser-favorite-{index}"))
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex_none()
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(move |style| style.bg(rgb(palette.status_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            let parent = this.parent.clone();
                            let path = favorite_path.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = parent.update(cx, |app, cx| {
                                    app.toggle_favorite(path.clone(), cx);
                                    app.focus_viewer(window, cx);
                                });
                            });
                        }),
                    )
                    .child(Icon::new(IconName::Heart).size(px(16.0)).text_color(rgb(
                        if favorite {
                            palette.accent
                        } else {
                            palette.muted_text
                        },
                    ))),
            )
            .into_any_element()
    }

    pub(crate) fn render_controls(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let filters_active =
            !self.search_query.trim().is_empty() || self.extension_filter.is_some();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_2()
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Icon::new(IconName::Search)
                            .size(px(14.0))
                            .text_color(rgb(palette.muted_text)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.search_input).focus_ring(false)),
                    )
                    .children((!self.search_query.is_empty()).then(|| {
                        div()
                            .id("browser-clear-search")
                            .w(px(26.0))
                            .h(px(26.0))
                            .flex_none()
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
                                    this.search_input.update(cx, |input, cx| {
                                        input.set_value("", window, cx);
                                    });
                                }),
                            )
                            .child(
                                Icon::new(IconName::Close)
                                    .size(px(13.0))
                                    .text_color(rgb(palette.muted_text)),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.folder_history_button(
                        "browser-folder-back",
                        IconName::ChevronLeft,
                        self.can_go_back,
                        -1,
                        palette,
                        cx,
                    ))
                    .child(self.format_filter_button(palette, cx))
                    .child(self.folder_history_button(
                        "browser-folder-forward",
                        IconName::ChevronRight,
                        self.can_go_forward,
                        1,
                        palette,
                        cx,
                    ))
                    .children(filters_active.then(|| {
                        div()
                            .id("browser-clear-all-filters")
                            .ml_auto()
                            .px_2()
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .rounded_sm()
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(palette.muted_text))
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
                    })),
            )
            .when(self.show_format_menu, |controls| {
                controls.child(
                    div()
                        .flex()
                        .flex_col()
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.subtle_bg))
                        .overflow_y_scrollbar()
                        .max_h(px(150.0))
                        .child(self.format_option(
                            None,
                            tr(self.language, TextKey::AllFormats),
                            palette,
                            cx,
                        ))
                        .children(self.available_extensions.iter().cloned().map(|extension| {
                            self.format_option(
                                Some(extension.clone()),
                                extension.to_ascii_uppercase(),
                                palette,
                                cx,
                            )
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.filter_button(
                        "browser-filter-all",
                        tr(self.language, TextKey::AllImages),
                        !self.favorites_only,
                        BrowserFilterAction::ShowAll,
                        cx,
                    ))
                    .child(self.filter_button(
                        "browser-filter-favorites",
                        tr(self.language, TextKey::Favorites),
                        self.favorites_only,
                        BrowserFilterAction::ShowFavorites,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(
                        [
                            (ImageSort::Name, TextKey::SortName),
                            (ImageSort::Modified, TextKey::SortModified),
                            (ImageSort::Size, TextKey::SortSize),
                            (ImageSort::Extension, TextKey::SortType),
                        ]
                        .into_iter()
                        .map(|(sort, label)| self.sort_button(sort, tr(self.language, label), cx)),
                    )
                    .child(
                        div()
                            .id("browser-toggle-direction")
                            .w(px(28.0))
                            .h(px(24.0))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(palette.border))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.button_hover)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    let parent = this.parent.clone();
                                    window.defer(cx, move |_, cx| {
                                        let _ = parent.update(cx, |app, cx| {
                                            app.toggle_browser_sort_direction(cx);
                                        });
                                    });
                                }),
                            )
                            .child(
                                Icon::new(match self.direction {
                                    SortDirection::Ascending => IconName::ArrowUp,
                                    SortDirection::Descending => IconName::ArrowDown,
                                })
                                .size(px(14.0))
                                .text_color(rgb(palette.text)),
                            ),
                    ),
            )
    }

    fn folder_history_button(
        &self,
        id: &'static str,
        icon: IconName,
        enabled: bool,
        step: i32,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .w(px(26.0))
            .h(px(24.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.button_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            let parent = this.parent.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = parent.update(cx, |app, cx| {
                                    app.navigate_folder_history(step, window, cx);
                                });
                            });
                        }),
                    )
            })
            .child(Icon::new(icon).size(px(15.0)).text_color(rgb(if enabled {
                palette.text
            } else {
                palette.muted_text
            })))
    }
}

fn format_metadata(size_bytes: u64, modified: Option<SystemTime>) -> String {
    let size = format_file_size(size_bytes);
    let Some(modified) = modified else {
        return size;
    };
    let date: DateTime<Local> = modified.into();
    format!("{size} · {}", date.format("%Y-%m-%d %H:%M"))
}

fn is_vector(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("svg") || extension.eq_ignore_ascii_case("svgz")
        })
}
