use std::path::PathBuf;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, Subscription, WeakEntity, Window,
};
use lumia_core::{AnnotationDocument, AppSettings, FolderNavigation, SettingsGroup, ViewerSession};

use crate::browser_panel::BrowserPanel;
use crate::browser_state::BrowserState;
use crate::community_plugins::CommunityPluginsState;
use crate::editing::EditState;
use crate::large_image::LargeImageSession;
use crate::load_state::ImageLoadState;
use crate::load_state::PreparedImage;
use crate::palette::{apply_component_theme, Palette};
use crate::persistence::load_settings;
use crate::plugin_management::PluginManagementState;
use crate::plugin_state::PluginUiState;
use crate::preview_cache::{PreviewCache, PreviewPreloadState};
use crate::slideshow::SlideshowState;
use crate::startup_benchmark::StartupBenchmark;
use crate::ui_state::UiState;
use crate::APP_TITLE;

pub(crate) struct LumiaApp {
    pub(crate) self_handle: WeakEntity<LumiaApp>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) viewer: ViewerSession,
    pub(crate) navigation: FolderNavigation,
    pub(crate) browser_catalog: FolderNavigation,
    pub(crate) browser_state: BrowserState,
    pub(crate) browser: Entity<BrowserPanel>,
    pub(crate) loads: ImageLoadState,
    pub(crate) preview_cache: PreviewCache,
    pub(crate) preview_preloads: PreviewPreloadState,
    pub(crate) navigation_direction: i32,
    pub(crate) startup_benchmark: Option<StartupBenchmark>,
    pub(crate) large_image: LargeImageSession<PreparedImage>,
    pub(crate) editing: EditState,
    pub(crate) slideshow: SlideshowState,
    pub(crate) comparison: Option<crate::comparison::ComparisonState>,
    pub(crate) display_resample: crate::display_resample::ResamplePreview,
    pub(crate) plugins: PluginUiState,
    pub(crate) plugin_management: PluginManagementState,
    pub(crate) community_plugins: CommunityPluginsState,
    pub(crate) annotations: AnnotationDocument,
    /// Editable text field for the annotation plugin's text tool, owned by the
    /// host so typing survives re-renders of the declarative panel model.
    pub(crate) annotation_text_input: Option<Entity<InputState>>,
    pub(crate) annotation_text_input_subscription: Option<Subscription>,
    pub(crate) ui: UiState,
    pub(crate) settings: AppSettings,
    pub(crate) activation_subscription: Option<Subscription>,
    pub(crate) window_active: bool,
    pub(crate) window_title: String,
}

impl LumiaApp {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        initial_path: Option<PathBuf>,
        startup_started: Option<std::time::Instant>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let settings = load_settings();
        let component_palette = Palette::dark(settings.theme_accent);
        crate::shell::apply_native_dark_theme();
        let plugins = PluginUiState::new();
        let plugin_management = PluginManagementState::from_registry(&plugins.registry);
        let browser = cx.new(|cx| BrowserPanel::new(window, &settings, component_palette, cx));
        let mut app = Self {
            self_handle: WeakEntity::new_invalid(),
            focus_handle,
            viewer: ViewerSession::default(),
            navigation: FolderNavigation::default(),
            browser_catalog: FolderNavigation::default(),
            browser_state: BrowserState::default(),
            browser,
            loads: ImageLoadState::default(),
            preview_cache: PreviewCache::default(),
            preview_preloads: PreviewPreloadState::default(),
            navigation_direction: 1,
            startup_benchmark: startup_started.map(StartupBenchmark::new),
            large_image: LargeImageSession::default(),
            editing: EditState::default(),
            slideshow: SlideshowState::default(),
            plugins,
            plugin_management,
            comparison: None,
            display_resample: Default::default(),
            community_plugins: CommunityPluginsState::default(),
            annotations: AnnotationDocument::default(),
            annotation_text_input: None,
            annotation_text_input_subscription: None,
            ui: UiState::default(),
            settings,
            activation_subscription: None,
            window_active: window.is_window_active(),
            window_title: APP_TITLE.to_string(),
        };
        apply_component_theme(cx, component_palette);
        app.activation_subscription =
            Some(cx.observe_window_activation(window, |app, window, cx| {
                let was_active = app.window_active;
                app.window_active = window.is_window_active();
                if app.window_active
                    && !was_active
                    && app.ui.show_settings_panel
                    && app.ui.active_settings_group == SettingsGroup::FileAssociations
                {
                    app.refresh_file_associations(cx);
                }
                cx.notify();
            }));
        app.rebuild_keybindings(cx);

        if let Some(path) = initial_path {
            app.load_image(path, Some(window), cx);
        }
        app
    }

    pub(crate) fn set_self_handle(
        &mut self,
        self_handle: WeakEntity<LumiaApp>,
        cx: &mut Context<Self>,
    ) {
        self.self_handle = self_handle;
        let browser_parent = self.self_handle.clone();
        self.browser.update(cx, |browser, _| {
            browser.attach_parent(browser_parent);
        });
        cx.notify();
    }

    pub(crate) fn is_viewer_blocked(&self) -> bool {
        self.ui.show_settings_panel || self.editing.mode.is_some()
    }

    pub(crate) fn focus_viewer(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }
}

impl Focusable for LumiaApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
