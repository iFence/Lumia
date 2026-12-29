use std::{path::PathBuf, rc::Rc};

use gpui_kit::{Action, App, Context, KeyBinding, KeyBindingContextPredicate, Window};
use lumia_core::{default_shortcuts, Language, ResampleFilter, ShortcutId, ThemeAccent};

use crate::app::LumiaApp;
use crate::palette::{apply_component_theme, Palette};
use crate::persistence::save_settings;
use crate::{
    About, CloseComparison, CompareImages, DeleteImage, ExitFullscreen, FocusBrowserSearch,
    NextFolder, NextImage, OpenFile, OpenSettings, PreviousFolder, PreviousImage, Quit,
    SelectLanguage, SelectResampleFilter, SelectThemeAccent, ToggleComparisonTarget,
    ToggleFavorite, ToggleFullscreen, ToggleImageInfo, ToggleStatusBarLock, ZoomFit, ZoomIn,
    ZoomOut,
};

impl LumiaApp {
    pub(crate) fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.settings.language = language;
        let _ = save_settings(&self.settings);
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn set_theme_accent(&mut self, accent: ThemeAccent, cx: &mut Context<Self>) {
        self.settings.theme_accent = accent;
        let _ = save_settings(&self.settings);
        apply_component_theme(cx, Palette::dark(accent));
        self.sync_browser_panel(cx);
        cx.notify();
    }

    pub(crate) fn set_check_updates_on_startup(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.check_updates_on_startup = enabled;
        let _ = save_settings(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_resample_filter(&mut self, filter: ResampleFilter, cx: &mut Context<Self>) {
        self.settings.resample_filter = filter;
        let _ = save_settings(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_url_download_directory(
        &mut self,
        directory: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.settings.url_download_directory = directory;
        let _ = save_settings(&self.settings);
        cx.notify();
    }

    pub(crate) fn choose_url_download_directory(&mut self, cx: &mut Context<Self>) {
        let initial_directory = self
            .settings
            .url_download_directory
            .clone()
            .filter(|path| path.is_dir());
        let handle = self.self_handle.clone();
        cx.spawn(async move |_this, cx| {
            let selected = cx
                .background_executor()
                .spawn(async move {
                    let mut dialog = rfd::FileDialog::new();
                    if let Some(directory) = initial_directory {
                        dialog = dialog.set_directory(directory);
                    }
                    dialog.pick_folder()
                })
                .await;
            let Some(directory) = selected else {
                return;
            };
            let _ = handle.update(cx, |this, cx| {
                this.set_url_download_directory(Some(directory), cx);
            });
        })
        .detach();
    }

    pub(crate) fn apply_selected_language(
        &mut self,
        action: &SelectLanguage,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_language(action.0, cx);
    }

    pub(crate) fn apply_selected_theme_accent(
        &mut self,
        action: &SelectThemeAccent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_theme_accent(action.0, cx);
    }

    pub(crate) fn apply_selected_resample_filter(
        &mut self,
        action: &SelectResampleFilter,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_resample_filter(action.0, cx);
    }

    pub(crate) fn rebuild_keybindings(&self, cx: &mut Context<Self>) {
        let keymap = cx.key_bindings();
        let component_bindings = preserve_non_lumia_bindings(keymap.borrow().bindings());
        cx.clear_key_bindings();
        cx.bind_keys(component_bindings);
        let shortcuts = &self.settings.shortcuts;
        let mut bindings = Vec::new();
        let lumia_context = KeyBindingContextPredicate::parse("Lumia").ok().map(Rc::new);
        let viewer_context = KeyBindingContextPredicate::parse("Lumia && !Input")
            .ok()
            .map(Rc::new);
        let non_comparison_context =
            KeyBindingContextPredicate::parse("Lumia && !Input && !Comparison")
                .ok()
                .map(Rc::new);

        if let Some(key) = shortcuts.get(&ShortcutId::OpenFile) {
            bindings.extend(load_shortcut_binding(
                key,
                OpenFile,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ZoomIn) {
            bindings.extend(load_shortcut_binding(
                key,
                ZoomIn,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ZoomOut) {
            bindings.extend(load_shortcut_binding(
                key,
                ZoomOut,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ZoomFit) {
            bindings.extend(load_shortcut_binding(
                key,
                ZoomFit,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ToggleFullscreen) {
            bindings.extend(load_shortcut_binding(
                key,
                ToggleFullscreen,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ExitFullscreen) {
            bindings.extend(load_shortcut_binding(
                key,
                ExitFullscreen,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ToggleImageInfo) {
            bindings.extend(load_shortcut_binding(
                key,
                ToggleImageInfo,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ToggleStatusBarLock) {
            bindings.extend(load_shortcut_binding(
                key,
                ToggleStatusBarLock,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::NextImage) {
            bindings.extend(load_shortcut_binding(
                key,
                NextImage,
                viewer_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::PreviousImage) {
            bindings.extend(load_shortcut_binding(
                key,
                PreviousImage,
                viewer_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::OpenSettings) {
            bindings.extend(load_shortcut_binding(
                key,
                OpenSettings,
                lumia_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::About) {
            bindings.extend(load_shortcut_binding(key, About, lumia_context.clone(), cx));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::Quit) {
            bindings.extend(load_shortcut_binding(key, Quit, lumia_context.clone(), cx));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::PreviousFolder) {
            bindings.extend(load_shortcut_binding(
                key,
                PreviousFolder,
                non_comparison_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::NextFolder) {
            bindings.extend(load_shortcut_binding(
                key,
                NextFolder,
                non_comparison_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::ToggleFavorite) {
            bindings.extend(load_shortcut_binding(
                key,
                ToggleFavorite,
                non_comparison_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::DeleteImage) {
            bindings.extend(load_shortcut_binding(
                key,
                DeleteImage,
                non_comparison_context.clone(),
                cx,
            ));
        }
        if let Some(key) = shortcuts.get(&ShortcutId::FocusBrowserSearch) {
            bindings.extend(load_shortcut_binding(
                key,
                FocusBrowserSearch,
                non_comparison_context,
                cx,
            ));
        }
        bindings.extend(comparison_keybindings());
        cx.bind_keys(bindings);
    }

    pub(crate) fn start_recording_shortcut(
        &mut self,
        shortcut_id: ShortcutId,
        cx: &mut Context<Self>,
    ) {
        self.ui.recording_shortcut = Some(shortcut_id);
        cx.notify();
    }

    pub(crate) fn stop_recording_shortcut(&mut self, cx: &mut Context<Self>) {
        self.ui.recording_shortcut = None;
        cx.notify();
    }

    pub(crate) fn handle_shortcut_recording(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shortcut_id) = self.ui.recording_shortcut else {
            return;
        };
        if event.keystroke.key == "escape" {
            self.stop_recording_shortcut(cx);
            return;
        }

        let binding = event.keystroke.unparse(cx.platform_info().os);
        if binding.is_empty() || ["shift", "ctrl", "alt", "cmd"].contains(&binding.as_str()) {
            return;
        }
        cx.stop_propagation();
        self.settings.shortcuts.insert(shortcut_id, binding);
        let _ = save_settings(&self.settings);
        self.rebuild_keybindings(cx);
        self.stop_recording_shortcut(cx);
    }

    pub(crate) fn reset_shortcut(&mut self, shortcut_id: ShortcutId, cx: &mut Context<Self>) {
        if let Some(binding) = default_shortcuts().get(&shortcut_id) {
            self.settings.shortcuts.insert(shortcut_id, binding.clone());
        } else {
            self.settings.shortcuts.remove(&shortcut_id);
        }
        let _ = save_settings(&self.settings);
        self.rebuild_keybindings(cx);
        cx.notify();
    }

    pub(crate) fn reset_all_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.settings.shortcuts = default_shortcuts();
        let _ = save_settings(&self.settings);
        self.rebuild_keybindings(cx);
        cx.notify();
    }

    pub(crate) fn get_shortcut_binding(&self, shortcut_id: ShortcutId) -> String {
        self.settings
            .shortcuts
            .get(&shortcut_id)
            .cloned()
            .unwrap_or_default()
    }
}

fn load_shortcut_binding(
    keystroke: &str,
    action: impl Action,
    context: Option<Rc<KeyBindingContextPredicate>>,
    cx: &App,
) -> Option<KeyBinding> {
    KeyBinding::load(keystroke, Box::new(action), context, false, None, cx).ok()
}

fn comparison_keybindings() -> [KeyBinding; 3] {
    [
        KeyBinding::new("ctrl-alt-c", CompareImages, Some("Lumia")),
        KeyBinding::new("tab", ToggleComparisonTarget, Some("Lumia && Comparison")),
        KeyBinding::new("escape", CloseComparison, Some("Lumia && Comparison")),
    ]
}

fn is_lumia_shortcut_action(action: &dyn Action) -> bool {
    action.as_any().is::<OpenFile>()
        || action.as_any().is::<ZoomIn>()
        || action.as_any().is::<ZoomOut>()
        || action.as_any().is::<ZoomFit>()
        || action.as_any().is::<ToggleFullscreen>()
        || action.as_any().is::<ExitFullscreen>()
        || action.as_any().is::<ToggleImageInfo>()
        || action.as_any().is::<ToggleStatusBarLock>()
        || action.as_any().is::<NextImage>()
        || action.as_any().is::<PreviousImage>()
        || action.as_any().is::<OpenSettings>()
        || action.as_any().is::<About>()
        || action.as_any().is::<Quit>()
        || action.as_any().is::<CompareImages>()
        || action.as_any().is::<ToggleComparisonTarget>()
        || action.as_any().is::<CloseComparison>()
        || action.as_any().is::<PreviousFolder>()
        || action.as_any().is::<NextFolder>()
        || action.as_any().is::<ToggleFavorite>()
        || action.as_any().is::<DeleteImage>()
        || action.as_any().is::<FocusBrowserSearch>()
}

fn preserve_non_lumia_bindings<'a>(
    bindings: impl Iterator<Item = &'a KeyBinding>,
) -> Vec<KeyBinding> {
    bindings
        .filter(|binding| !is_lumia_shortcut_action(binding.action()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::input::Paste;
    use gpui_kit::{KeyContext, Keymap, Keystroke};

    use super::*;

    #[test]
    fn comparison_shortcuts_do_not_shadow_normal_viewer_shortcuts() {
        let mut bindings = vec![
            KeyBinding::new("tab", ToggleImageInfo, Some("Lumia")),
            KeyBinding::new("escape", ExitFullscreen, Some("Lumia")),
        ];
        bindings.extend(comparison_keybindings());
        let keymap = Keymap::new(bindings);
        for (key, normal, comparison) in [
            (
                "tab",
                Box::new(ToggleImageInfo) as Box<dyn Action>,
                Box::new(ToggleComparisonTarget) as Box<dyn Action>,
            ),
            (
                "escape",
                Box::new(ExitFullscreen),
                Box::new(CloseComparison),
            ),
        ] {
            for (context, expected) in [("Lumia", normal), ("Lumia Comparison", comparison)] {
                let (matches, _) = keymap.bindings_for_input(
                    &[Keystroke::parse(key).unwrap()],
                    &[KeyContext::parse(context).unwrap()],
                );
                assert_eq!(
                    matches[0].action().as_any().type_id(),
                    expected.as_any().type_id()
                );
            }
        }
        assert!(preserve_non_lumia_bindings(keymap.bindings()).is_empty());
    }

    #[test]
    fn rebuilding_shortcuts_preserves_component_input_bindings() {
        let keymap = Keymap::new(vec![
            KeyBinding::new("cmd-v", Paste, Some("Input")),
            KeyBinding::new("cmd-o", OpenFile, Some("Lumia")),
        ]);

        let preserved = preserve_non_lumia_bindings(keymap.bindings());

        assert_eq!(preserved.len(), 1);
        assert!(preserved[0].action().as_any().is::<Paste>());
    }

    #[test]
    fn image_navigation_does_not_steal_arrow_keys_from_text_inputs() {
        let keymap = Keymap::new(vec![KeyBinding::new(
            "right",
            NextImage,
            Some("Lumia && !Input"),
        )]);
        let key = [Keystroke::parse("right").unwrap()];

        let (viewer_matches, _) =
            keymap.bindings_for_input(&key, &[KeyContext::parse("Lumia").unwrap()]);
        let (input_matches, _) = keymap.bindings_for_input(
            &key,
            &[
                KeyContext::parse("Lumia").unwrap(),
                KeyContext::parse("Input").unwrap(),
            ],
        );

        assert_eq!(viewer_matches.len(), 1);
        assert!(input_matches.is_empty());
    }
}
