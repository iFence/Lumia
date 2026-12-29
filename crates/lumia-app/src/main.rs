#![windows_subsystem = "windows"]

// The `#[derive(Action)]` / `#[action(...)]` macros expand to `gpui::...` paths.
// GPUI now reaches the app through the `gpui-kit` facade, so expose the kit
// under the `gpui` name for those macro expansions to resolve.
extern crate gpui_kit as gpui;

mod annotation_export;
mod annotation_overlay;
mod annotation_text_input;
mod app;
mod bootstrap;
mod browser_actions;
mod browser_controls;
mod browser_panel;
mod browser_panel_controls;
mod browser_panel_render;
mod browser_state;
mod cli;
mod common_decode;
mod community_index;
mod community_plugins;
mod community_text;
mod comparison;
mod comparison_navigation;
mod comparison_transform;
mod crop_overlay;
mod custom_icons;
mod display_resample;
mod edit_discard;
mod editing;
mod editing_export;
mod editing_panel;
mod file_association_actions;
mod file_association_state;
mod i18n;
mod image_decode_policy;
mod image_info;
mod image_loading;
mod image_metadata;
mod image_overview;
mod large_image;
mod large_image_render;
mod load_state;
mod location;
mod palette;
mod persistence;
mod platform_open;
mod plugin_catalog;
mod plugin_controls;
mod plugin_installation;
mod plugin_management;
mod plugin_package;
mod plugin_panel;
mod plugin_state;
mod preferences;
mod preview_cache;
mod professional_decode;
mod professional_preview;
mod render;
mod reqwest_client;
mod settings_about;
mod settings_association_formats;
mod settings_associations;
mod settings_general;
mod settings_installed_plugins;
mod settings_plugins;
mod settings_shortcuts;
mod settings_ui;
mod shell;
mod single_instance;
mod slideshow;
mod startup_benchmark;
mod status_bar;
mod status_bar_comparison;
mod thumbnails;
mod tile_cache;
mod ui_state;
mod update_check;
mod url_download;
mod util;
mod viewer_actions;
mod viewer_benchmark;
mod viewer_files;
mod viewer_overlays;
mod widgets;
mod window_actions;

use gpui_kit::{actions, Action};
use lumia_core::{Language, ResampleFilter, ThemeAccent};
use serde::Deserialize;

pub(crate) const STATUS_BAR_HEIGHT: f32 = 36.0;
pub(crate) const STATUS_CONTROL_HEIGHT: f32 = 24.0;
/// Small gap between a status-bar popup and the bar's top edge.
pub(crate) const STATUS_MENU_GAP: f32 = 4.0;
/// Distance from the status bar's bottom edge to the bottom edge of popups
/// anchored to the bar, so they clear the bar with a gap.
pub(crate) const STATUS_MENU_BOTTOM: f32 = STATUS_BAR_HEIGHT + STATUS_MENU_GAP;
/// Distance from a status-bar control's bottom edge to the bottom edge of its
/// popup, lifting it clear of the bar's top edge with a gap.
pub(crate) const STATUS_MENU_CONTROL_OFFSET: f32 =
    STATUS_CONTROL_HEIGHT + (STATUS_BAR_HEIGHT - STATUS_CONTROL_HEIGHT) / 2.0 + STATUS_MENU_GAP;
pub(crate) const EDIT_PANEL_WIDTH: f32 = 320.0;
pub(crate) const BROWSER_PANEL_WIDTH: f32 = 304.0;
pub(crate) const PLUGIN_PANEL_WIDTH: f32 = 288.0;
pub(crate) const ZOOM_BUTTON_WIDTH: f32 = 80.0;
pub(crate) const ZOOM_MENU_WIDTH: f32 = 148.0;
pub(crate) const ZOOM_MENU_RIGHT: f32 = 48.0;
pub(crate) const ZOOM_MENU_ITEM_HEIGHT: f32 = 28.0;
pub(crate) const ZOOM_MENU_HEIGHT: f32 = 16.0 + 9.0 * ZOOM_MENU_ITEM_HEIGHT;
pub(crate) const ZOOM_MENU_HOVER_MARGIN: f32 = 12.0;
pub(crate) const EDIT_MENU_WIDTH: f32 = 184.0;
pub(crate) const EDIT_MENU_ITEM_HEIGHT: f32 = 30.0;
/// Height of the edit menu popup, including padding and room for the
/// "unavailable" note, used to size its hover keep-open zone.
pub(crate) const EDIT_MENU_HEIGHT: f32 = 16.0 + 3.0 * EDIT_MENU_ITEM_HEIGHT;
pub(crate) const APP_TITLE: &str = "Lumia";
/// Wayland `app_id` / X11 `WM_CLASS` for the viewer window. Kept in sync with
/// the `lumia.desktop` entry so compositors can match window rules and resolve
/// the application icon.
pub(crate) const APP_ID: &str = "lumia";

#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = lumia, no_json)]
pub(crate) struct SelectLanguage(pub(crate) Language);

#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = lumia, no_json)]
pub(crate) struct SelectThemeAccent(pub(crate) ThemeAccent);

#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = lumia, no_json)]
pub(crate) struct SelectResampleFilter(pub(crate) ResampleFilter);

actions!(
    lumia,
    [
        OpenFile,
        NextImage,
        PreviousImage,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        RotateClockwise,
        RotateCounterClockwise,
        ToggleFullscreen,
        ExitFullscreen,
        ToggleImageInfo,
        ToggleStatusBarLock,
        OpenSettings,
        About,
        CheckForUpdates,
        CompareImages,
        ToggleComparisonTarget,
        CloseComparison,
        PreviousFolder,
        NextFolder,
        ToggleFavorite,
        DeleteImage,
        FocusBrowserSearch,
        Quit
    ]
);

fn main() -> anyhow::Result<()> {
    let process_started = std::time::Instant::now();
    let command = cli::parse();

    match command {
        cli::CliCommand::RegisterContextMenu => {
            shell::register_context_menu()?;
            println!("Lumia registered for supported image formats.");
            Ok(())
        }
        cli::CliCommand::UnregisterContextMenu => {
            shell::unregister_context_menu()?;
            println!("Lumia removed from system context menu.");
            Ok(())
        }
        cli::CliCommand::VerifyPluginPackage(path) => {
            let package = plugin_package::verify_official_package_file(&path)?;
            println!(
                "Verified signed plugin package {} {} for {}/{}.",
                package.manifest.plugin_id,
                package.manifest.version,
                package.manifest.target_os,
                package.manifest.target_arch
            );
            Ok(())
        }
        cli::CliCommand::BenchmarkImages(path) => viewer_benchmark::run(&path, process_started),
        cli::CliCommand::BenchmarkStartup(path) => {
            bootstrap::run_gui(Some(path), Some(process_started))
        }
        #[cfg(target_os = "windows")]
        cli::CliCommand::RepairFileAssociations => shell::repair_legacy_file_associations(),
        #[cfg(target_os = "windows")]
        cli::CliCommand::RegisterThumbnailHandler => {
            shell::register_svg_thumbnail_handler()?;
            println!("Lumia registered the SVG thumbnail provider for Explorer.");
            Ok(())
        }
        #[cfg(target_os = "windows")]
        cli::CliCommand::UnregisterThumbnailHandler => {
            shell::unregister_svg_thumbnail_handler()?;
            println!("Lumia removed the SVG thumbnail provider from Explorer.");
            Ok(())
        }
        cli::CliCommand::OpenFile(path) => bootstrap::run_gui(Some(path), None),
        cli::CliCommand::Normal => {
            #[cfg(target_os = "windows")]
            ensure_file_associations_on_first_launch();
            #[cfg(target_os = "windows")]
            ensure_svg_thumbnail_handler();
            bootstrap::run_gui(None, None)
        }
    }
}

#[cfg(target_os = "windows")]
fn ensure_file_associations_on_first_launch() {
    match shell::query_file_associations() {
        Ok(snapshot) if snapshot.configured => {}
        _ => {
            let extensions = lumia_core::supported_image_extensions()
                .iter()
                .map(|ext| (*ext).to_string())
                .collect::<std::collections::BTreeSet<_>>();
            if let Err(err) = shell::apply_file_associations(&extensions) {
                log_windows_error("first_launch_file_associations", &err);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn ensure_svg_thumbnail_handler() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(exe_dir) = exe.parent() else {
        return;
    };
    if shell::svg_thumbnail_handler_configured() {
        return;
    }
    // Only register when the provider DLL actually ships next to the app; a
    // bare executable (or a stripped portable copy) is not the right time to
    // point Explorer at a missing server.
    if !exe_dir.join("lumia_svg_thumbnail.dll").is_file() {
        return;
    }
    if let Err(err) = shell::register_svg_thumbnail_handler() {
        log_windows_error("first_launch_svg_thumbnail_handler", &err);
    }
}

#[cfg(target_os = "windows")]
fn log_windows_error(context: &str, error: &anyhow::Error) {
    let message = format!("[{context}] {error}\n");
    if let Ok(temp) = std::env::var("TEMP") {
        let dir = std::path::PathBuf::from(temp).join("Lumia");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("debug.log"), message);
    }
}
