use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{rgb, App, Hsla, Window};
use lumia_core::ThemeAccent;

use crate::app::LumiaApp;

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub(crate) viewer_bg: u32,
    pub(crate) toolbar_bg: u32,
    pub(crate) toolbar_bg_alpha: f32,
    pub(crate) panel_bg: u32,
    pub(crate) sidebar_bg: u32,
    pub(crate) subtle_bg: u32,
    pub(crate) button_hover: u32,
    pub(crate) status_hover: u32,
    pub(crate) border: u32,
    pub(crate) text: u32,
    pub(crate) muted_text: u32,
    pub(crate) error_text: u32,
    pub(crate) accent: u32,
    pub(crate) accent_hover: u32,
    pub(crate) accent_active: u32,
    pub(crate) accent_text: u32,
    pub(crate) accent_soft: u32,
}

impl Palette {
    pub(crate) fn dark(accent: ThemeAccent) -> Self {
        let accent = accent_color(accent);

        Self {
            viewer_bg: 0x202020,
            toolbar_bg: 0x181818,
            toolbar_bg_alpha: 0.72,
            panel_bg: 0x252525,
            sidebar_bg: 0x202020,
            subtle_bg: 0x2c2c2c,
            button_hover: mix(0x3a3a3a, accent, 0.28),
            status_hover: 0x2a2a2a,
            border: 0x3c3c3c,
            text: 0xf2f2f2,
            muted_text: 0xbdbdbd,
            error_text: 0xffb3b3,
            accent,
            accent_hover: mix(accent, 0xffffff, 0.14),
            accent_active: mix(accent, 0x000000, 0.16),
            accent_text: 0x101010,
            accent_soft: mix(0x252525, accent, 0.30),
        }
    }
}

/// Align gpui-kit components with Lumia's Windows 11-style dark surfaces.
///
/// The component library defaults to near-black popovers and switch thumbs.
/// Those tones disappear against Lumia's charcoal panels, so project the
/// viewer palette into the shared component theme while leaving the selected
/// user accent available for active controls.
pub(crate) fn apply_component_theme(cx: &mut App, palette: Palette) {
    if Theme::global(cx).mode != ThemeMode::Dark {
        Theme::change(ThemeMode::Dark, None, cx);
    }

    let panel = rgba_to_hsla(palette.panel_bg);
    let text = rgba_to_hsla(palette.text);
    let muted_text = rgba_to_hsla(palette.muted_text);
    let accent = rgba_to_hsla(palette.accent);
    let accent_hover = rgba_to_hsla(palette.accent_hover);
    let accent_active = rgba_to_hsla(palette.accent_active);
    let accent_text = rgba_to_hsla(palette.accent_text);
    let popover = rgba_to_hsla(0x2e2e2e);
    let switch_thumb = rgba_to_hsla(0xf2f2f2);

    Theme::update(cx, |theme| {
        theme.background = panel;
        theme.foreground = text;
        theme.border = rgba_to_hsla(palette.border);
        theme.input = rgba_to_hsla(0x505050);
        theme.popover = popover;
        theme.popover_foreground = text;

        theme.secondary = rgba_to_hsla(0x353535);
        theme.secondary_hover = rgba_to_hsla(0x3f3f3f);
        theme.secondary_active = rgba_to_hsla(0x2c2c2c);
        theme.secondary_foreground = text;
        theme.accent = rgba_to_hsla(0x383838);
        theme.accent_foreground = text;
        theme.muted = rgba_to_hsla(0x4a4a4a);
        theme.muted_foreground = muted_text;

        theme.primary = accent;
        theme.primary_hover = accent_hover;
        theme.primary_active = accent_active;
        theme.primary_foreground = accent_text;
        theme.button = rgba_to_hsla(0x343434);
        theme.button_hover = rgba_to_hsla(0x3c3c3c);
        theme.button_active = rgba_to_hsla(0x2d2d2d);
        theme.button_foreground = text;
        theme.button_primary = accent;
        theme.button_primary_hover = accent_hover;
        theme.button_primary_active = accent_active;
        theme.button_primary_foreground = accent_text;

        theme.colors.list = popover;
        theme.list_even = rgba_to_hsla(0x2a2a2a);
        theme.list_head = rgba_to_hsla(0x2a2a2a);
        theme.list_hover = rgba_to_hsla(0x3a3a3a);
        theme.list_active = rgba_to_hsla(0x3a3a3a);
        theme.list_active_border = accent;

        theme.switch = rgba_to_hsla(0x5a5a5a);
        theme.switch_thumb = switch_thumb;
        theme.ring = accent;
        theme.selection = rgb(palette.accent).opacity(0.36).into();
        theme.caret = text;
        theme.link = accent;
        theme.link_hover = accent_hover;
        theme.link_active = accent_active;
        theme.slider_bar = rgba_to_hsla(0x4f4f4f);
        theme.slider_thumb = switch_thumb;
    });
}

fn rgba_to_hsla(value: u32) -> Hsla {
    rgb(value).into()
}

fn accent_color(accent: ThemeAccent) -> u32 {
    match accent {
        ThemeAccent::Blue => 0x2389da,
        ThemeAccent::Green => 0x2a9d8f,
        ThemeAccent::Orange => 0xf2a900,
        ThemeAccent::Rose => 0xe56b8c,
    }
}

fn mix(base: u32, overlay: u32, amount: f32) -> u32 {
    let amount = amount.clamp(0.0, 1.0);
    let base_r = ((base >> 16) & 0xff) as f32;
    let base_g = ((base >> 8) & 0xff) as f32;
    let base_b = (base & 0xff) as f32;
    let overlay_r = ((overlay >> 16) & 0xff) as f32;
    let overlay_g = ((overlay >> 8) & 0xff) as f32;
    let overlay_b = (overlay & 0xff) as f32;

    let r = (base_r + (overlay_r - base_r) * amount).round() as u32;
    let g = (base_g + (overlay_g - base_g) * amount).round() as u32;
    let b = (base_b + (overlay_b - base_b) * amount).round() as u32;

    (r << 16) | (g << 8) | b
}

impl LumiaApp {
    pub(crate) fn palette(&self, _window: &Window) -> Palette {
        Palette::dark(self.settings.theme_accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_colors_use_named_palette_values() {
        assert_eq!(accent_color(ThemeAccent::Blue), 0x2389da);
        assert_eq!(accent_color(ThemeAccent::Green), 0x2a9d8f);
        assert_eq!(accent_color(ThemeAccent::Orange), 0xf2a900);
        assert_eq!(accent_color(ThemeAccent::Rose), 0xe56b8c);
    }
}
