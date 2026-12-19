use gpui_kit::component::{button::ButtonVariants as _, Disableable as _, Icon};
use gpui_kit::component::{
    button::{Button, ButtonRounded},
    kbd::Kbd,
    menu::{DropdownMenu, PopupMenu},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, rgb, AnyElement, Context, InteractiveElement, IntoElement, Keystroke, MouseButton,
    MouseDownEvent, ParentElement, StatefulInteractiveElement, Styled, Window,
};

use crate::app::LumiaApp;
use crate::palette::Palette;

pub(crate) const CONTEXT_MENU_ITEM_HEIGHT: f32 = 28.0;

pub(crate) fn context_menu_item(
    id: &'static str,
    label: &'static str,
    shortcut: Option<Keystroke>,
    palette: Palette,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &MouseDownEvent, &mut Window, &mut Context<LumiaApp>) + 'static,
) -> gpui_kit::AnyElement {
    context_menu_item_enabled(id, label, true, shortcut, palette, cx, on_click)
}

pub(crate) fn context_menu_item_enabled(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    shortcut: Option<Keystroke>,
    palette: Palette,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &MouseDownEvent, &mut Window, &mut Context<LumiaApp>) + 'static,
) -> gpui_kit::AnyElement {
    div()
        .id(id)
        .w_full()
        .h(px(CONTEXT_MENU_ITEM_HEIGHT))
        .px_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .text_color(rgb(if enabled {
            palette.text
        } else {
            palette.muted_text
        }))
        .when(enabled, |item| {
            item.cursor_pointer()
                .hover(move |style| style.bg(rgb(palette.button_hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event, window, cx| {
                        cx.stop_propagation();
                        on_click(this, event, window, cx);
                    }),
                )
        })
        .child(label)
        .children(shortcut.map(|keystroke| Kbd::new(keystroke).outline()))
        .into_any_element()
}

pub(crate) fn edit_menu_item(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    palette: Palette,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &MouseDownEvent, &mut Window, &mut Context<LumiaApp>) + 'static,
) -> gpui_kit::AnyElement {
    div()
        .id(id)
        .w_full()
        .h(px(30.0))
        .px_3()
        .flex()
        .items_center()
        .rounded_sm()
        .text_sm()
        .text_color(rgb(if enabled {
            palette.text
        } else {
            palette.muted_text
        }))
        .when(enabled, |item| {
            item.cursor_pointer()
                .hover(move |style| style.bg(rgb(palette.button_hover)))
                .on_mouse_down(MouseButton::Left, cx.listener(on_click))
        })
        .child(label)
        .into_any_element()
}

pub(crate) fn settings_group_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    palette: Palette,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &gpui_kit::ClickEvent, &mut Window, &mut Context<LumiaApp>)
        + 'static,
) -> gpui_kit::AnyElement {
    let label_color = if active {
        palette.text
    } else {
        palette.muted_text
    };
    let row_bg = if active {
        rgb(palette.accent_soft)
    } else {
        rgb(palette.sidebar_bg).opacity(0.0)
    };
    let hover_bg = if active {
        rgb(palette.accent_soft)
    } else {
        rgb(palette.button_hover)
    };
    let indicator_bg = if active {
        rgb(palette.accent)
    } else {
        rgb(palette.sidebar_bg).opacity(0.0)
    };

    div()
        .id(id)
        .w_full()
        .flex_none()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(row_bg)
        .text_color(rgb(label_color))
        .hover(move |style| style.bg(hover_bg).text_color(rgb(palette.text)))
        .on_click(cx.listener(on_click))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .child(div().w(px(3.0)).h(px(14.0)).rounded_sm().bg(indicator_bg))
                .child(div().text_sm().child(label)),
        )
        .into_any_element()
}

pub(crate) fn settings_dropdown_button(
    id: &'static str,
    label: &'static str,
    menu: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> gpui_kit::AnyElement {
    Button::new(format!("{id}-trigger"))
        .w(px(172.0))
        .h(px(36.0))
        .px_3()
        .label(label)
        .outline()
        .rounded(ButtonRounded::Size(px(4.0)))
        .dropdown_caret(true)
        .dropdown_menu(move |popup, window, cx| menu(popup.min_w(px(172.0)), window, cx))
        .into_any_element()
}

pub(crate) fn settings_action_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    disabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::AnyElement {
    let button = Button::new(id)
        .h(px(32.0))
        .px_3()
        .label(label)
        .disabled(disabled)
        .on_click(on_click);
    if primary {
        button.primary().into_any_element()
    } else {
        button.outline().into_any_element()
    }
}

pub(crate) fn edit_option_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    palette: Palette,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &gpui_kit::ClickEvent, &mut Window, &mut Context<LumiaApp>)
        + 'static,
) -> gpui_kit::AnyElement {
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(if active {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if active {
            palette.accent_soft
        } else {
            palette.subtle_bg
        }))
        .text_xs()
        .text_color(rgb(if active {
            palette.text
        } else {
            palette.muted_text
        }))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(palette.button_hover)))
        .on_click(cx.listener(on_click))
        .child(label)
        .into_any_element()
}

pub(crate) fn settings_label(title: &'static str) -> impl gpui_kit::IntoElement {
    div().flex_1().text_sm().child(title)
}

pub(crate) fn shortcut_record_button(
    id: &'static str,
    current_binding: String,
    is_recording: bool,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &gpui_kit::ClickEvent, &mut Window, &mut Context<LumiaApp>)
        + 'static,
) -> gpui_kit::AnyElement {
    let button = Button::new(id)
        .min_w(px(132.0))
        .h(px(32.0))
        .px_3()
        .on_click(cx.listener(on_click));

    if is_recording {
        button.primary().label("…").into_any_element()
    } else {
        match Keystroke::parse_with_os(&current_binding, cx.platform_info().os) {
            Ok(stroke) => button
                .ghost()
                .child(Kbd::new(stroke).outline())
                .into_any_element(),
            Err(_) => button.ghost().label(current_binding).into_any_element(),
        }
    }
}

pub(crate) fn shortcut_reset_button(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<LumiaApp>,
    on_click: impl Fn(&mut LumiaApp, &gpui_kit::ClickEvent, &mut Window, &mut Context<LumiaApp>)
        + 'static,
) -> gpui_kit::AnyElement {
    Button::new(id)
        .label(label)
        .ghost()
        .compact()
        .on_click(cx.listener(on_click))
        .into_any_element()
}

impl LumiaApp {
    pub(crate) fn render_status_icon_button(
        &self,
        id: &'static str,
        icon: impl Into<Icon>,
        enabled: bool,
        palette: Palette,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut LumiaApp, &MouseDownEvent, &mut Window, &mut Context<LumiaApp>) + 'static,
    ) -> AnyElement {
        let icon_color = if enabled {
            palette.text
        } else {
            palette.muted_text
        };

        div()
            .id(id)
            .w(px(28.0))
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .hover(move |style| style.bg(rgb(palette.status_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    if enabled {
                        on_click(this, event, window, cx);
                    }
                }),
            )
            .child(Icon::new(icon).size(px(16.0)).text_color(rgb(icon_color)))
            .into_any_element()
    }

    pub(crate) fn render_status_text(
        &self,
        label: impl Into<String>,
        palette: Palette,
    ) -> AnyElement {
        div()
            .px_2()
            .text_sm()
            .text_color(rgb(palette.muted_text))
            .child(label.into())
            .into_any_element()
    }
}
