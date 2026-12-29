use gpui_kit::component::{tooltip::Tooltip, Icon, IconName};
use gpui_kit::{
    div, px, rgb, AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window,
};

use crate::app::LumiaApp;
use crate::i18n::{tr, TextKey};
use crate::palette::Palette;

impl LumiaApp {
    pub(crate) fn render_browser_toggle_button(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.folder_browser_pinned();
        let tooltip = tr(
            self.settings.language,
            if active {
                TextKey::UnpinFolderBrowser
            } else {
                TextKey::PinFolderBrowser
            },
        );
        self.status_icon_toggle(
            "status-folder-browser",
            IconName::PanelLeft,
            active,
            tooltip,
            palette,
            cx,
            |this, window, cx| this.toggle_folder_browser(window, cx),
        )
    }

    pub(crate) fn render_favorite_button(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let enabled = self.image_path().is_some();
        let active = self.image_path().is_some_and(|path| self.is_favorite(path));
        let tooltip = tr(
            self.settings.language,
            if active {
                TextKey::RemoveFavorite
            } else {
                TextKey::AddFavorite
            },
        );
        let path = self.image_path().map(|path| path.to_path_buf());
        self.status_icon_toggle(
            "status-favorite",
            IconName::Heart,
            active && enabled,
            tooltip,
            palette,
            cx,
            move |this, window, cx| {
                if let Some(path) = path.clone() {
                    this.toggle_favorite(path, cx);
                    this.focus_viewer(window, cx);
                }
            },
        )
    }

    fn status_icon_toggle(
        &self,
        id: &'static str,
        icon: IconName,
        active: bool,
        tooltip: &'static str,
        palette: Palette,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut LumiaApp, &mut Window, &mut Context<LumiaApp>) + Clone + 'static,
    ) -> AnyElement {
        let color = if active { palette.accent } else { palette.text };
        div()
            .id(id)
            .w(px(28.0))
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(palette.status_hover)))
            .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    on_click(this, window, cx);
                }),
            )
            .child(Icon::new(icon).size(px(16.0)).text_color(rgb(color)))
            .into_any_element()
    }
}
