use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::is_supported_image_extension;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSort {
    #[default]
    Name,
    Modified,
    Size,
    Extension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageFileEntry {
    path: PathBuf,
    size_bytes: u64,
    modified: Option<SystemTime>,
}

impl ImageFileEntry {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    pub fn modified(&self) -> Option<SystemTime> {
        self.modified
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderNavigation {
    entries: Vec<ImageFileEntry>,
    paths: Vec<PathBuf>,
}

impl FolderNavigation {
    pub fn scan(current_path: &Path) -> io::Result<Self> {
        Self::scan_sorted(current_path, ImageSort::Name, SortDirection::Ascending)
    }

    pub fn scan_sorted(
        current_path: &Path,
        sort: ImageSort,
        direction: SortDirection,
    ) -> io::Result<Self> {
        let Some(parent) = current_path.parent() else {
            return Ok(Self::default());
        };
        Self::scan_directory(parent, sort, direction)
    }

    pub fn scan_directory(
        directory: &Path,
        sort: ImageSort,
        direction: SortDirection,
    ) -> io::Result<Self> {
        let entries = std::fs::read_dir(directory)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(is_supported_image_extension)
            })
            .map(|path| {
                let metadata = std::fs::metadata(&path).ok();
                ImageFileEntry {
                    path,
                    size_bytes: metadata.as_ref().map_or(0, |metadata| metadata.len()),
                    modified: metadata.and_then(|metadata| metadata.modified().ok()),
                }
            })
            .collect::<Vec<_>>();
        Ok(Self::from_entries(entries).sorted_by(sort, direction))
    }

    /// Keep entries whose file name contains the query and, when supplied,
    /// whose extension matches the selected type. Matching is
    /// case-insensitive and the query is trimmed at both ends.
    pub fn filtered(&self, query: &str, extension: Option<&str>) -> Self {
        let needle = query.trim().to_lowercase();
        let extension = extension
            .map(|extension| extension.trim_start_matches('.').to_ascii_lowercase())
            .filter(|extension| !extension.is_empty());
        let entries = self
            .entries
            .iter()
            .filter(|entry| {
                let name = entry
                    .path
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().to_lowercase());
                let query_matches = needle.is_empty() || name.contains(&needle);
                let extension_matches = extension.as_ref().is_none_or(|selected| {
                    entry
                        .path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|actual| actual.eq_ignore_ascii_case(selected))
                });
                query_matches && extension_matches
            })
            .cloned()
            .collect();
        Self::from_entries(entries)
    }

    /// Lower-case extensions present in the catalog, in stable display order.
    pub fn available_extensions(&self) -> Vec<String> {
        let mut extensions = self
            .entries
            .iter()
            .filter_map(|entry| {
                entry
                    .path
                    .extension()
                    .and_then(|extension| extension.to_str())
            })
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>();
        extensions.sort();
        extensions.dedup();
        extensions
    }

    pub fn sorted_by(&self, sort: ImageSort, direction: SortDirection) -> Self {
        let mut entries = self.entries.clone();
        entries.sort_by(|left, right| compare_entries(left, right, sort, direction));
        Self::from_entries(entries)
    }

    pub fn retain_paths(&self, mut predicate: impl FnMut(&Path) -> bool) -> Self {
        let entries = self
            .entries
            .iter()
            .filter(|entry| predicate(&entry.path))
            .cloned()
            .collect();
        Self::from_entries(entries)
    }

    pub fn entries(&self) -> &[ImageFileEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|candidate| candidate == path)
    }

    pub fn remove(&mut self, path: &Path) {
        self.entries.retain(|entry| entry.path != path);
        self.paths.retain(|candidate| candidate != path);
    }

    pub fn current_index(&self, current_path: &Path) -> Option<usize> {
        self.paths.iter().position(|path| path == current_path)
    }

    pub fn step_path(&self, current_path: &Path, step: i32) -> Option<&Path> {
        let current_index = self.current_index(current_path)?;
        let next_index = (current_index as i32 + step).rem_euclid(self.paths.len() as i32) as usize;
        self.paths.get(next_index).map(PathBuf::as_path)
    }

    pub fn adjacent_paths(&self, current_path: &Path) -> Vec<PathBuf> {
        let Some(current_index) = self.current_index(current_path) else {
            return Vec::new();
        };
        [-1, 1]
            .into_iter()
            .filter_map(|offset| {
                let index = current_index as i32 + offset;
                (index >= 0)
                    .then_some(index as usize)
                    .and_then(|index| self.paths.get(index))
                    .cloned()
            })
            .collect()
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    fn from_entries(entries: Vec<ImageFileEntry>) -> Self {
        let paths = entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect::<Vec<_>>();
        Self { entries, paths }
    }
}

fn compare_entries(
    left: &ImageFileEntry,
    right: &ImageFileEntry,
    sort: ImageSort,
    direction: SortDirection,
) -> Ordering {
    if sort == ImageSort::Modified {
        match (left.modified, right.modified) {
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            _ => {}
        }
    }
    let primary = match sort {
        ImageSort::Name => compare_names(left, right),
        ImageSort::Modified => compare_optional_time(left.modified, right.modified),
        ImageSort::Size => left.size_bytes.cmp(&right.size_bytes),
        ImageSort::Extension => extension(&left.path)
            .cmp(extension(&right.path))
            .then_with(|| compare_names(left, right)),
    };
    let primary = match direction {
        SortDirection::Ascending => primary,
        SortDirection::Descending => primary.reverse(),
    };
    primary.then_with(|| compare_names(left, right))
}

fn compare_names(left: &ImageFileEntry, right: &ImageFileEntry) -> Ordering {
    left.path
        .file_name()
        .and_then(|name| name.to_str())
        .cmp(&right.path.file_name().and_then(|name| name.to_str()))
}

fn compare_optional_time(left: Option<SystemTime>, right: Option<SystemTime>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lumia-navigation-{nonce}"))
    }

    #[test]
    fn scan_filters_sorts_and_navigates_with_wraparound() {
        let dir = temp_dir();
        std::fs::create_dir(&dir).unwrap();
        for name in ["c.PNG", "a.jpg", "b.txt", "b.heic", "d.psd", "e.PSB"] {
            std::fs::write(dir.join(name), []).unwrap();
        }

        let current = dir.join("a.jpg");
        let navigation = FolderNavigation::scan(&current).unwrap();
        let names = navigation
            .paths()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, ["a.jpg", "b.heic", "c.PNG", "d.psd", "e.PSB"]);
        assert_eq!(
            navigation.step_path(&current, -1),
            Some(dir.join("e.PSB").as_path())
        );
        assert_eq!(
            navigation.step_path(&current, 1),
            Some(dir.join("b.heic").as_path())
        );
        assert_eq!(
            navigation.adjacent_paths(&current),
            vec![dir.join("b.heic")]
        );

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remove_drops_only_the_deleted_path() {
        let dir = temp_dir();
        std::fs::create_dir(&dir).unwrap();
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            std::fs::write(dir.join(name), []).unwrap();
        }

        let mut navigation = FolderNavigation::scan(&dir.join("a.jpg")).unwrap();
        navigation.remove(&dir.join("b.jpg"));
        let names = navigation
            .paths()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, ["a.jpg", "c.jpg"]);
        assert_eq!(navigation.len(), 2);
        navigation.remove(&dir.join("missing.jpg"));
        assert_eq!(navigation.len(), 2);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sorting_changes_order_without_losing_entries() {
        let dir = temp_dir();
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("b.JPG"), [1]).unwrap();
        std::fs::write(dir.join("a.jpg"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join("c.png"), [1, 2]).unwrap();

        let navigation = FolderNavigation::scan(&dir.join("a.jpg")).unwrap();
        let by_size = navigation.sorted_by(ImageSort::Size, SortDirection::Descending);
        let names = by_size
            .paths()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, ["a.jpg", "c.png", "b.JPG"]);
        assert_eq!(by_size.entries().len(), 3);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn favorite_filter_keeps_the_same_sort_order() {
        let dir = temp_dir();
        std::fs::create_dir(&dir).unwrap();
        for name in ["c.png", "a.jpg", "b.webp"] {
            std::fs::write(dir.join(name), [1]).unwrap();
        }
        let navigation = FolderNavigation::scan(&dir.join("b.webp")).unwrap();
        let filtered = navigation.retain_paths(|path| {
            path.file_name()
                .is_some_and(|name| name == "a.jpg" || name == "c.png")
        });
        let names = filtered
            .paths()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, ["a.jpg", "c.png"]);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn filtering_matches_names_and_extensions_case_insensitively() {
        let directory = temp_dir();
        std::fs::create_dir(&directory).unwrap();
        for name in ["Holiday.JPG", "holiday-2.png", "portrait.webp"] {
            std::fs::write(directory.join(name), [1]).unwrap();
        }
        let current = directory.join("portrait.webp");
        let navigation = FolderNavigation::scan(&current).unwrap();

        let by_name = navigation.filtered("  HOLIDAY ", None);
        assert_eq!(
            by_name
                .paths()
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            ["Holiday.JPG", "holiday-2.png"]
        );

        let by_type = navigation.filtered("", Some("JPG"));
        assert_eq!(by_type.len(), 1);
        assert_eq!(navigation.available_extensions(), ["jpg", "png", "webp"]);

        std::fs::remove_dir_all(directory).unwrap();
    }
}
