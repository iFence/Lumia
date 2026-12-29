use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    div, px, rgb, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled,
};
use lumia_core::ImageSort;

use crate::browser_panel::BrowserPanel;
use crate::browser_panel_render::BrowserFilterAction;
use crate::i18n::{tr, TextKey};
use crate::palette::Palette;

impl BrowserPanel {
    pub(crate) fn format_filter_button(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = self
            .extension_filter
            .as_ref()
            .map(|extension| extension.to_ascii_uppercase())
            .unwrap_or_else(|| tr(self.language, TextKey::AllFormats).to_string());
        div()
            .id("browser-format-filter")
            .flex_1()
            .min_w_0()
            .h(px(24.0))
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .rounded_sm()
            .cursor_pointer()
            .text_xs()
            .text_color(rgb(palette.text))
            .bg(rgb(palette.subtle_bg))
            .hover(move |style| style.bg(rgb(palette.button_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.show_format_menu = !this.show_format_menu;
                    cx.notify();
                }),
            )
            .child(div().truncate().child(label))
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(13.0))
                    .text_color(rgb(palette.muted_text)),
            )
    }

    pub(crate) fn format_option(
        &self,
        extension: Option<String>,
        label: impl Into<gpui_kit::SharedString>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = label.into();
        let active = self.extension_filter == extension;
        let selected = extension.clone();
        div()
            .id(format!(
                "browser-format-option-{}",
                extension.as_deref().unwrap_or("all")
            ))
            .h(px(28.0))
            .px_2()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .text_xs()
            .text_color(rgb(if active { palette.accent } else { palette.text }))
            .hover(move |style| style.bg(rgb(palette.button_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.show_format_menu = false;
                    let parent = this.parent.clone();
                    let extension = selected.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = parent.update(cx, |app, cx| {
                            app.set_browser_extension_filter(extension, cx);
                        });
                    });
                }),
            )
            .child(label)
            .children(active.then(|| {
                Icon::new(IconName::Check)
                    .size(px(13.0))
                    .text_color(rgb(palette.accent))
            }))
    }

    pub(crate) fn filter_button(
        &self,
        id: &'static str,
        label: &'static str,
        active: bool,
        action: BrowserFilterAction,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = self.palette;
        div()
            .id(id)
            .flex_1()
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .bg(rgb(if active {
                palette.accent_soft
            } else {
                palette.subtle_bg
            }))
            .text_color(rgb(if active {
                palette.text
            } else {
                palette.muted_text
            }))
            .hover(move |style| style.bg(rgb(palette.button_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    let parent = this.parent.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = parent.update(cx, |app, cx| {
                            app.set_browser_favorites_only(
                                matches!(action, BrowserFilterAction::ShowFavorites),
                                cx,
                            );
                        });
                    });
                }),
            )
            .child(label)
    }

    pub(crate) fn sort_button(
        &self,
        sort: ImageSort,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = self.palette;
        let active = self.sort == sort;
        div()
            .id(format!("browser-sort-{sort:?}"))
            .px_1()
            .h(px(24.0))
            .flex()
            .items_center()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .text_color(rgb(if active {
                palette.accent
            } else {
                palette.muted_text
            }))
            .hover(move |style| style.bg(rgb(palette.button_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    let parent = this.parent.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = parent.update(cx, |app, cx| {
                            app.set_browser_sort(sort, cx);
                        });
                    });
                }),
            )
            .child(label)
    }
}
