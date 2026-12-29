use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use crate::{ImageSort, SortDirection};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutId {
    OpenFile,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ToggleFullscreen,
    ExitFullscreen,
    ToggleImageInfo,
    ToggleStatusBarLock,
    NextImage,
    PreviousImage,
    OpenSettings,
    About,
    Quit,
    PreviousFolder,
    NextFolder,
    ToggleFavorite,
    DeleteImage,
    FocusBrowserSearch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: Language,
    #[serde(default)]
    pub theme_accent: ThemeAccent,
    /// Filter applied when resampling images for display.
    #[serde(default)]
    pub resample_filter: ResampleFilter,
    #[serde(default)]
    pub browser_sort: ImageSort,
    #[serde(default)]
    pub browser_sort_direction: SortDirection,
    #[serde(default)]
    pub browser_favorites_only: bool,
    #[serde(default)]
    pub show_folder_browser: bool,
    #[serde(default)]
    pub favorite_paths: BTreeSet<PathBuf>,
    #[serde(
        default = "default_shortcuts",
        deserialize_with = "deserialize_shortcuts"
    )]
    pub shortcuts: HashMap<ShortcutId, String>,
    #[serde(default = "default_check_updates_on_startup")]
    pub check_updates_on_startup: bool,
    #[serde(default)]
    pub skipped_update_version: Option<String>,
    #[serde(default)]
    pub url_download_directory: Option<PathBuf>,
    #[serde(default)]
    pub last_folder: Option<PathBuf>,
}

fn default_check_updates_on_startup() -> bool {
    true
}

fn deserialize_shortcuts<'de, D>(deserializer: D) -> Result<HashMap<ShortcutId, String>, D::Error>
where
    D: Deserializer<'de>,
{
    let saved = HashMap::<ShortcutId, String>::deserialize(deserializer)?;
    let mut shortcuts = default_shortcuts();
    shortcuts.extend(saved);
    Ok(shortcuts)
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::English,
            theme_accent: ThemeAccent::default(),
            resample_filter: ResampleFilter::default(),
            browser_sort: ImageSort::Name,
            browser_sort_direction: SortDirection::Ascending,
            browser_favorites_only: false,
            show_folder_browser: false,
            favorite_paths: BTreeSet::new(),
            shortcuts: default_shortcuts(),
            check_updates_on_startup: true,
            skipped_update_version: None,
            url_download_directory: None,
            last_folder: None,
        }
    }
}

/// Platform-appropriate default keybindings.
pub fn default_shortcuts() -> HashMap<ShortcutId, String> {
    let mut map = HashMap::new();

    // On Windows, use ctrl-; on macOS the user can re-record to cmd-
    #[cfg(target_os = "macos")]
    {
        map.insert(ShortcutId::OpenFile, "cmd-o".into());
        map.insert(ShortcutId::ZoomIn, "cmd-=".into());
        map.insert(ShortcutId::ZoomOut, "cmd--".into());
        map.insert(ShortcutId::ZoomFit, "cmd-0".into());
        map.insert(ShortcutId::ToggleFullscreen, "cmd-enter".into());
        map.insert(ShortcutId::ExitFullscreen, "escape".into());
        map.insert(ShortcutId::ToggleImageInfo, "tab".into());
        map.insert(ShortcutId::ToggleStatusBarLock, "cmd-l".into());
        map.insert(ShortcutId::NextImage, "right".into());
        map.insert(ShortcutId::PreviousImage, "left".into());
        map.insert(ShortcutId::OpenSettings, "cmd-,".into());
        map.insert(ShortcutId::About, "cmd-h".into());
        map.insert(ShortcutId::Quit, "cmd-q".into());
        map.insert(ShortcutId::PreviousFolder, "alt-left".into());
        map.insert(ShortcutId::NextFolder, "alt-right".into());
        map.insert(ShortcutId::ToggleFavorite, "f".into());
        map.insert(ShortcutId::DeleteImage, "cmd-backspace".into());
        map.insert(ShortcutId::FocusBrowserSearch, "cmd-f".into());
    }
    #[cfg(not(target_os = "macos"))]
    {
        map.insert(ShortcutId::OpenFile, "ctrl-o".into());
        map.insert(ShortcutId::ZoomIn, "ctrl-=".into());
        map.insert(ShortcutId::ZoomOut, "ctrl--".into());
        map.insert(ShortcutId::ZoomFit, "ctrl-0".into());
        map.insert(ShortcutId::ToggleFullscreen, "f11".into());
        map.insert(ShortcutId::ExitFullscreen, "escape".into());
        map.insert(ShortcutId::ToggleImageInfo, "tab".into());
        map.insert(ShortcutId::ToggleStatusBarLock, "ctrl-l".into());
        map.insert(ShortcutId::NextImage, "right".into());
        map.insert(ShortcutId::PreviousImage, "left".into());
        map.insert(ShortcutId::OpenSettings, "ctrl-,".into());
        map.insert(ShortcutId::About, "ctrl-h".into());
        map.insert(ShortcutId::Quit, "ctrl-q".into());
        map.insert(ShortcutId::PreviousFolder, "alt-left".into());
        map.insert(ShortcutId::NextFolder, "alt-right".into());
        map.insert(ShortcutId::ToggleFavorite, "f".into());
        map.insert(ShortcutId::DeleteImage, "delete".into());
        map.insert(ShortcutId::FocusBrowserSearch, "ctrl-f".into());
    }
    map
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    English,
    Chinese,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeAccent {
    Blue,
    Green,
    Orange,
    Rose,
}

impl Default for ThemeAccent {
    fn default() -> Self {
        Self::Blue
    }
}

/// Resampling filter used when preparing display-sized image bitmaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResampleFilter {
    NearestNeighbor,
    Bilinear,
    Lanczos,
}

impl Default for ResampleFilter {
    fn default() -> Self {
        Self::Lanczos
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    General,
    Plugins,
    FileAssociations,
    Shortcuts,
    About,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_settings_default_to_english_and_blue_accent() {
        let settings = AppSettings::default();

        assert_eq!(settings.language, Language::English);
        assert_eq!(settings.theme_accent, ThemeAccent::Blue);
        assert_eq!(settings.resample_filter, ResampleFilter::Lanczos);
        assert!(!settings.shortcuts.is_empty());
        assert!(settings.check_updates_on_startup);
    }

    #[test]
    fn app_settings_round_trip_through_json() {
        let settings = AppSettings {
            language: Language::Chinese,
            theme_accent: ThemeAccent::Rose,
            resample_filter: ResampleFilter::NearestNeighbor,
            browser_sort: ImageSort::Modified,
            browser_sort_direction: SortDirection::Descending,
            browser_favorites_only: true,
            show_folder_browser: true,
            favorite_paths: BTreeSet::from([PathBuf::from("photo.jpg")]),
            shortcuts: default_shortcuts(),
            check_updates_on_startup: false,
            skipped_update_version: Some("0.1.1".into()),
            url_download_directory: Some(PathBuf::from("downloads")),
            last_folder: Some(PathBuf::from("photos")),
        };

        let json = serde_json::to_string(&settings).expect("serialize settings");
        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize settings");

        assert_eq!(parsed, settings);
    }

    #[test]
    fn missing_resample_filter_in_json_defaults_to_lanczos() {
        let json = r#"{"language":"English","theme":"Light"}"#;
        let parsed: AppSettings =
            serde_json::from_str(json).expect("deserialize without resample filter");
        assert_eq!(parsed.resample_filter, ResampleFilter::Lanczos);
        assert_eq!(parsed.browser_sort, ImageSort::Name);
        assert_eq!(parsed.browser_sort_direction, SortDirection::Ascending);
        assert!(!parsed.browser_favorites_only);
        assert!(parsed.favorite_paths.is_empty());
        assert!(parsed.url_download_directory.is_none());
        assert!(parsed.last_folder.is_none());
    }

    #[test]
    fn missing_shortcuts_in_json_uses_defaults() {
        let json = r#"{"language":"English","theme":"Light"}"#;
        let parsed: AppSettings =
            serde_json::from_str(json).expect("deserialize without shortcuts field");
        assert_eq!(parsed.theme_accent, ThemeAccent::Blue);
        assert_eq!(parsed.shortcuts, default_shortcuts());
        assert!(parsed.check_updates_on_startup);
    }

    #[test]
    fn status_bar_lock_defaults_to_platform_shortcut() {
        let expected = if cfg!(target_os = "macos") {
            "cmd-l"
        } else {
            "ctrl-l"
        };
        assert_eq!(
            default_shortcuts()
                .get(&ShortcutId::ToggleStatusBarLock)
                .map(String::as_str),
            Some(expected)
        );
    }

    #[test]
    fn explicitly_empty_shortcuts_use_defaults() {
        let json = r#"{"language":"English","theme":"Light","shortcuts":{}}"#;
        let parsed: AppSettings =
            serde_json::from_str(json).expect("deserialize with empty shortcuts");
        assert_eq!(parsed.theme_accent, ThemeAccent::Blue);
        assert_eq!(parsed.shortcuts, default_shortcuts());
    }

    #[test]
    fn browsing_and_file_actions_have_keyboard_defaults() {
        let shortcuts = default_shortcuts();

        assert!(shortcuts.contains_key(&ShortcutId::PreviousFolder));
        assert!(shortcuts.contains_key(&ShortcutId::NextFolder));
        assert!(shortcuts.contains_key(&ShortcutId::ToggleFavorite));
        assert!(shortcuts.contains_key(&ShortcutId::DeleteImage));
        assert!(shortcuts.contains_key(&ShortcutId::FocusBrowserSearch));
    }

    #[test]
    fn partial_shortcuts_preserve_overrides_and_fill_missing_defaults() {
        let json = r#"{"language":"English","theme":"Light","shortcuts":{"open_file":"alt-o"}}"#;
        let parsed: AppSettings =
            serde_json::from_str(json).expect("deserialize with partial shortcuts");
        let defaults = default_shortcuts();

        assert_eq!(
            parsed.shortcuts.get(&ShortcutId::OpenFile),
            Some(&"alt-o".to_string())
        );
        assert_eq!(
            parsed.shortcuts.get(&ShortcutId::OpenSettings),
            defaults.get(&ShortcutId::OpenSettings)
        );
        assert_eq!(parsed.shortcuts.len(), defaults.len());
    }

    #[test]
    fn shortcut_id_serializes_as_snake_case() {
        let id = ShortcutId::OpenFile;
        let json = serde_json::to_string(&id).expect("serialize");
        assert_eq!(json, r#""open_file""#);
    }

    #[test]
    fn shortcut_id_deserializes_from_snake_case() {
        let json = r#""open_file""#;
        let id: ShortcutId = serde_json::from_str(json).expect("deserialize");
        assert_eq!(id, ShortcutId::OpenFile);
    }
}
