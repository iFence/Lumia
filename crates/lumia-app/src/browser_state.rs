use std::path::PathBuf;

use lumia_core::FolderHistory;

/// Session state for the folder browser.
///
/// The catalog itself lives in `LumiaApp`; this state only tracks the user's
/// current filter, navigation history, and the latest asynchronous scan.
#[derive(Default)]
pub(crate) struct BrowserState {
    pub(crate) query: String,
    pub(crate) extension_filter: Option<String>,
    pub(crate) history: FolderHistory,
    pub(crate) folder: Option<PathBuf>,
    scan_generation: u64,
    last_folder_open_generation: u64,
    pub(crate) scanning: bool,
    pub(crate) scan_error: Option<String>,
}

impl BrowserState {
    pub(crate) fn set_folder(&mut self, folder: Option<PathBuf>) -> bool {
        if self.folder == folder {
            return false;
        }
        self.folder = folder;
        self.query.clear();
        self.extension_filter = None;
        true
    }

    pub(crate) fn clear_filters(&mut self) -> bool {
        let changed = !self.query.is_empty() || self.extension_filter.is_some();
        self.query.clear();
        self.extension_filter = None;
        changed
    }

    pub(crate) fn begin_scan(&mut self) -> u64 {
        self.scan_generation = self.scan_generation.wrapping_add(1);
        self.scanning = true;
        self.scan_error = None;
        self.scan_generation
    }

    pub(crate) fn finish_scan(&mut self, generation: u64, error: Option<String>) -> bool {
        if self.scan_generation != generation {
            return false;
        }
        self.scanning = false;
        self.scan_error = error;
        true
    }

    /// Invalidate an in-flight scan when the user leaves a folder. A native
    /// directory read cannot be interrupted portably, but its completion is
    /// rejected by the generation check and the UI stops presenting it.
    pub(crate) fn cancel_scan(&mut self) {
        self.scan_generation = self.scan_generation.wrapping_add(1);
        self.scanning = false;
        self.scan_error = None;
    }

    pub(crate) fn begin_last_folder_open(&mut self) -> u64 {
        self.last_folder_open_generation = self.last_folder_open_generation.wrapping_add(1);
        self.last_folder_open_generation
    }

    pub(crate) fn is_current_last_folder_open(&self, generation: u64) -> bool {
        self.last_folder_open_generation == generation
    }

    pub(crate) fn cancel_last_folder_open(&mut self) {
        self.last_folder_open_generation = self.last_folder_open_generation.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_folders_clears_file_filters_but_same_folder_does_not() {
        let mut state = BrowserState::default();
        assert!(state.set_folder(Some(PathBuf::from("one"))));
        state.query = "portrait".into();
        state.extension_filter = Some("jpg".into());

        assert!(!state.set_folder(Some(PathBuf::from("one"))));
        assert_eq!(state.query, "portrait");
        assert!(state.set_folder(Some(PathBuf::from("two"))));
        assert!(state.query.is_empty());
        assert!(state.extension_filter.is_none());
    }

    #[test]
    fn stale_scan_results_cannot_replace_the_current_status() {
        let mut state = BrowserState::default();
        let old = state.begin_scan();
        let current = state.begin_scan();

        assert!(!state.finish_scan(old, Some("old failure".into())));
        assert!(state.scanning);
        assert!(state.finish_scan(current, None));
        assert!(!state.scanning);
        assert!(state.scan_error.is_none());
    }

    #[test]
    fn a_user_navigation_cancels_a_pending_last_folder_open() {
        let mut state = BrowserState::default();
        let pending = state.begin_last_folder_open();
        assert!(state.is_current_last_folder_open(pending));

        state.cancel_last_folder_open();

        assert!(!state.is_current_last_folder_open(pending));
    }
}
