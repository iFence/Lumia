use std::path::{Path, PathBuf};

/// Session-local history of the folders the user has browsed.
///
/// Each entry remembers the last image viewed in that folder so going back
/// restores the useful position without changing the folder's sort order or
/// filters. Moving between images in the same folder updates the current entry
/// instead of creating noisy duplicate history entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderHistory {
    entries: Vec<PathBuf>,
    cursor: Option<usize>,
}

impl FolderHistory {
    pub fn record(&mut self, image_path: PathBuf) {
        let folder = directory(image_path.as_path());
        if let Some(cursor) = self.cursor {
            if self.entries.get(cursor).and_then(|path| path.parent()) == folder {
                self.entries[cursor] = image_path;
                return;
            }
            self.entries.truncate(cursor + 1);
        }
        self.entries.push(image_path);
        self.cursor = Some(self.entries.len().saturating_sub(1));
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor.is_some_and(|cursor| cursor > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor
            .is_some_and(|cursor| cursor + 1 < self.entries.len())
    }

    pub fn back(&mut self) -> Option<PathBuf> {
        let cursor = self.cursor?;
        let next = cursor.checked_sub(1)?;
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }

    pub fn forward(&mut self) -> Option<PathBuf> {
        let cursor = self.cursor?;
        let next = cursor + 1;
        let path = self.entries.get(next)?.clone();
        self.cursor = Some(next);
        Some(path)
    }

    pub fn remove(&mut self, image_path: &Path) {
        let Some(cursor) = self.cursor else {
            return;
        };
        let Some(removed_index) = self.entries.iter().position(|path| path == image_path) else {
            return;
        };
        self.entries.remove(removed_index);
        if self.entries.is_empty() {
            self.cursor = None;
        } else if removed_index < cursor {
            self.cursor = Some(cursor - 1);
        } else {
            self.cursor = Some(cursor.min(self.entries.len() - 1));
        }
    }
}

fn directory(path: &Path) -> Option<&Path> {
    path.parent()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_folder_changes_replace_the_current_visit() {
        let mut history = FolderHistory::default();
        history.record(PathBuf::from("/photos/a.jpg"));
        history.record(PathBuf::from("/photos/b.jpg"));

        assert!(!history.can_go_back());
        assert_eq!(history.back(), None);
    }

    #[test]
    fn back_and_forward_restore_the_last_image_from_each_folder() {
        let mut history = FolderHistory::default();
        history.record(PathBuf::from("/photos/a.jpg"));
        history.record(PathBuf::from("/photos/b.jpg"));
        history.record(PathBuf::from("/work/chart.png"));
        history.record(PathBuf::from("/work/logo.svg"));

        assert!(history.can_go_back());
        assert_eq!(history.back(), Some(PathBuf::from("/photos/b.jpg")));

        // Browsing in the restored folder updates that visit and keeps the
        // forward entry available until the user opens another folder.
        history.record(PathBuf::from("/photos/c.jpg"));
        assert_eq!(history.forward(), Some(PathBuf::from("/work/logo.svg")));
        assert!(!history.can_go_forward());
    }

    #[test]
    fn opening_a_new_folder_after_going_back_discards_stale_forward_entries() {
        let mut history = FolderHistory::default();
        history.record(PathBuf::from("/photos/a.jpg"));
        history.record(PathBuf::from("/work/chart.png"));
        assert_eq!(history.back(), Some(PathBuf::from("/photos/a.jpg")));

        history.record(PathBuf::from("/archive/old.jpg"));

        assert!(!history.can_go_forward());
        assert_eq!(history.back(), Some(PathBuf::from("/photos/a.jpg")));
    }

    #[test]
    fn deleting_a_history_entry_keeps_the_cursor_bounded() {
        let mut history = FolderHistory::default();
        history.record(PathBuf::from("/photos/a.jpg"));
        history.record(PathBuf::from("/work/chart.png"));
        history.remove(Path::new("/work/chart.png"));

        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn deleting_an_older_entry_does_not_shift_the_current_visit() {
        let mut history = FolderHistory::default();
        history.record(PathBuf::from("/one/a.jpg"));
        history.record(PathBuf::from("/two/b.jpg"));
        history.record(PathBuf::from("/three/c.jpg"));
        history.remove(Path::new("/one/a.jpg"));

        assert_eq!(history.back(), Some(PathBuf::from("/two/b.jpg")));
        assert!(!history.can_go_back());
    }
}
