use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

use lumia_core::DecodeCancellation;

pub(crate) struct PreviewPreloadJob {
    pub(crate) generation: u64,
    pub(crate) path: PathBuf,
    pub(crate) cancellation: DecodeCancellation,
}

#[derive(Default)]
pub(super) enum Destination {
    #[default]
    Cache,
    Current {
        generation: u64,
        cancellation: DecodeCancellation,
    },
}

#[derive(Default)]
pub(crate) struct PreviewPreloadState {
    generation: u64,
    cancellation: Option<DecodeCancellation>,
    queue: VecDeque<PathBuf>,
    active_path: Option<PathBuf>,
    destination: Destination,
}

impl PreviewPreloadState {
    /// Keep the worker's cancellation separate from the new document's
    /// token: later preloads must not cancel the displayed tile session.
    pub(crate) fn promote(
        &mut self,
        path: &Path,
        generation: u64,
        cancellation: &DecodeCancellation,
    ) -> bool {
        if self.active_path.as_deref() != Some(path) {
            return false;
        }
        self.queue.clear();
        self.destination = Destination::Current {
            generation,
            cancellation: cancellation.clone(),
        };
        true
    }

    /// Reschedule preloads around the current image. Queued and in-flight
    /// jobs whose path is still wanted are kept running so repeated
    /// scheduling (or stepping one image at a time) does not discard work
    /// that is about to become useful.
    pub(crate) fn restart(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut wanted: Vec<PathBuf> = Vec::new();
        for path in paths {
            if !wanted.contains(&path) {
                wanted.push(path);
            }
        }
        let active_wanted = self
            .active_path
            .as_ref()
            .is_some_and(|active| wanted.contains(active));
        if self.active_path.is_some() && !active_wanted {
            self.cancel();
        }
        if self.cancellation.is_none() {
            self.cancellation = Some(DecodeCancellation::default());
        }
        self.queue.retain(|path| wanted.contains(path));
        for path in wanted {
            if !self.queue.contains(&path) && self.active_path.as_ref() != Some(&path) {
                self.queue.push_back(path);
            }
        }
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(cancellation) = self.cancellation.take() {
            cancellation.cancel();
        }
        self.generation = self.generation.wrapping_add(1);
        self.queue.clear();
        self.active_path = None;
        self.destination = Destination::Cache;
    }

    pub(crate) fn next_job(&mut self) -> Option<PreviewPreloadJob> {
        if self.active_path.is_some() {
            return None;
        }
        let path = self.queue.pop_front()?;
        let cancellation = self.cancellation.clone()?;
        self.active_path = Some(path.clone());
        Some(PreviewPreloadJob {
            generation: self.generation,
            path,
            cancellation,
        })
    }

    pub(super) fn complete(&mut self, generation: u64) -> Option<Destination> {
        if self.generation != generation {
            return None;
        }
        self.active_path.take()?;
        Some(std::mem::take(&mut self.destination))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preloads_are_sequential_and_restart_cancels_old_work() {
        let mut state = PreviewPreloadState::default();
        state.restart([PathBuf::from("next.jpg"), PathBuf::from("previous.jpg")]);
        let old = state.next_job().unwrap();
        assert!(state.next_job().is_none());

        state.restart([PathBuf::from("new-next.jpg")]);
        assert!(old.cancellation.is_cancelled());
        assert!(state.complete(old.generation).is_none());
        let current = state.next_job().unwrap();
        assert_eq!(current.path, PathBuf::from("new-next.jpg"));
        assert!(matches!(
            state.complete(current.generation),
            Some(Destination::Cache)
        ));
    }

    #[test]
    fn stepping_onto_an_active_preload_reuses_it_once_and_discards_old_neighbors() {
        let mut state = PreviewPreloadState::default();
        state.restart(["next.jpg".into(), "prev.jpg".into()]);
        let job = state.next_job().unwrap();
        let current = DecodeCancellation::default();
        assert!(!state.promote(Path::new("prev.jpg"), 41, &current));
        assert!(state.promote(&job.path, 42, &current));
        assert!(!job.cancellation.is_cancelled());
        assert!(state.next_job().is_none());
        assert!(matches!(
            state.complete(job.generation),
            Some(Destination::Current { generation: 42, .. })
        ));
        assert!(state.complete(job.generation).is_none());
        assert!(state.next_job().is_none());
        state.cancel();
        assert!(!current.is_cancelled());
    }

    #[test]
    fn skipping_past_a_promoted_job_rejects_its_late_completion() {
        let mut state = PreviewPreloadState::default();
        state.restart(["b.jpg".into()]);
        let old = state.next_job().unwrap();
        assert!(state.promote(&old.path, 2, &DecodeCancellation::default()));
        state.cancel();
        state.restart(["d.jpg".into()]);
        let new = state.next_job().unwrap();
        assert!(old.cancellation.is_cancelled());
        assert!(state.complete(old.generation).is_none());
        assert!(matches!(
            state.complete(new.generation),
            Some(Destination::Cache)
        ));
    }

    #[test]
    fn restart_keeps_wanted_jobs_running_and_drops_stale_ones() {
        let mut state = PreviewPreloadState::default();
        state.restart([
            PathBuf::from("next.jpg"),
            PathBuf::from("prev.jpg"),
            PathBuf::from("stale.jpg"),
        ]);
        let active = state.next_job().unwrap();
        assert_eq!(active.path, PathBuf::from("next.jpg"));

        // Rescheduling around the same image keeps the in-flight job alive,
        // drops stale queue entries, and keeps wanted ones queued.
        state.restart([PathBuf::from("next.jpg"), PathBuf::from("prev.jpg")]);
        assert!(!active.cancellation.is_cancelled());
        assert!(state.complete(active.generation).is_some());

        let job = state.next_job().unwrap();
        assert_eq!(job.path, PathBuf::from("prev.jpg"));
        assert!(state.complete(job.generation).is_some());
        assert!(state.next_job().is_none());
    }
}
