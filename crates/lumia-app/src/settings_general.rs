use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    div, rgb, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window,
};
use lumia_core::{Language, ResampleFilter, ThemeAccent};

use crate::app::LumiaApp;
use crate::i18n::{tr, TextKey};
use crate::settings_ui::{language_text_key, resample_filter_text_key, theme_accent_text_key};
use crate::url_download::effective_url_download_directory;
use crate::widgets::{settings_action_button, settings_dropdown_button, settings_label};
use crate::{SelectLanguage, SelectResampleFilter, SelectThemeAccent};

impl LumiaApp {
    pub(crate) fn render_general_settings(
        &self,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let language = self.settings.language;
        let palette = self.palette(window);
        let selected_language = self.settings.language;
        let selected_accent = self.settings.theme_accent;
        let selected_filter = self.settings.resample_filter;
        let check_updates_on_startup = self.settings.check_updates_on_startup;
        let configured_download_directory = self.settings.url_download_directory.as_deref();
        let using_default_download_directory = configured_download_directory.is_none();
        let download_directory = effective_url_download_directory(configured_download_directory);
        let download_directory_display = download_directory.display().to_string();
        let download_directory_tooltip = download_directory_display.clone();
        let self_handle = self.self_handle.clone();
        let choose_download_directory_handle = self.self_handle.clone();
        let reset_download_directory_handle = self.self_handle.clone();

        div()
            .id("settings-general")
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_5()
            .p_5()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(settings_label(tr(language, TextKey::Language)))
                    .child(settings_dropdown_button(
                        "settings-language-select",
                        tr(language, language_text_key(selected_language)),
                        move |menu, _, _| {
                            menu.menu_with_check(
                                tr(language, TextKey::English),
                                selected_language == Language::English,
                                Box::new(SelectLanguage(Language::English)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::Chinese),
                                selected_language == Language::Chinese,
                                Box::new(SelectLanguage(Language::Chinese)),
                            )
                        },
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .child(tr(language, TextKey::UrlDownloadDirectory)),
                            )
                            .child(
                                div()
                                    .id("settings-url-download-directory-path")
                                    .truncate()
                                    .text_xs()
                                    .text_color(rgb(palette.muted_text))
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(download_directory_tooltip.clone())
                                            .build(window, cx)
                                    })
                                    .child(download_directory_display),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(settings_action_button(
                                "settings-url-download-directory-choose",
                                tr(language, TextKey::ChooseFolder),
                                false,
                                false,
                                move |_, _, cx| {
                                    let _ =
                                        choose_download_directory_handle.update(cx, |this, cx| {
                                            this.choose_url_download_directory(cx);
                                        });
                                },
                            ))
                            .child(settings_action_button(
                                "settings-url-download-directory-default",
                                tr(language, TextKey::UseDefaultFolder),
                                false,
                                using_default_download_directory,
                                move |_, _, cx| {
                                    let _ =
                                        reset_download_directory_handle.update(cx, |this, cx| {
                                            this.set_url_download_directory(None, cx);
                                        });
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(settings_label(tr(language, TextKey::ThemeColor)))
                    .child(settings_dropdown_button(
                        "settings-theme-accent-select",
                        tr(language, theme_accent_text_key(selected_accent)),
                        move |menu, _, _| {
                            menu.menu_with_check(
                                tr(language, TextKey::AccentBlue),
                                selected_accent == ThemeAccent::Blue,
                                Box::new(SelectThemeAccent(ThemeAccent::Blue)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::AccentGreen),
                                selected_accent == ThemeAccent::Green,
                                Box::new(SelectThemeAccent(ThemeAccent::Green)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::AccentOrange),
                                selected_accent == ThemeAccent::Orange,
                                Box::new(SelectThemeAccent(ThemeAccent::Orange)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::AccentRose),
                                selected_accent == ThemeAccent::Rose,
                                Box::new(SelectThemeAccent(ThemeAccent::Rose)),
                            )
                        },
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(settings_label(tr(language, TextKey::ScalingAlgorithm)))
                    .child(settings_dropdown_button(
                        "settings-resample-filter-select",
                        tr(language, resample_filter_text_key(selected_filter)),
                        move |menu, _, _| {
                            menu.menu_with_check(
                                tr(language, TextKey::FilterNearestNeighbor),
                                selected_filter == ResampleFilter::NearestNeighbor,
                                Box::new(SelectResampleFilter(ResampleFilter::NearestNeighbor)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::FilterBilinear),
                                selected_filter == ResampleFilter::Bilinear,
                                Box::new(SelectResampleFilter(ResampleFilter::Bilinear)),
                            )
                            .menu_with_check(
                                tr(language, TextKey::FilterLanczos),
                                selected_filter == ResampleFilter::Lanczos,
                                Box::new(SelectResampleFilter(ResampleFilter::Lanczos)),
                            )
                        },
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(settings_label(tr(language, TextKey::CheckUpdatesOnStartup)))
                    .child(
                        Switch::new("settings-check-updates-startup")
                            .checked(check_updates_on_startup)
                            .on_click({
                                let self_handle = self_handle.clone();
                                move |checked, _, cx| {
                                    let _ = self_handle.update(cx, |this, cx| {
                                        this.set_check_updates_on_startup(*checked, cx);
                                    });
                                }
                            }),
                    ),
            )
    }
}
