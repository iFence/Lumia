use std::fs::File;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use lumia_plugin_api::{
    JobCancelParams, JobOutput, JobRequest, JobStartResult, JobState, JobStatusResult,
    PluginManifest, PluginOperationDescriptor,
};
use tempfile::{NamedTempFile, TempDir};

use crate::process::PluginProcess;
use crate::{
    prepare_job_request, validate_cancel_request, validate_job_start, validate_job_status, Result,
};

/// Temporary directory owned by the host for exactly one job. Plugins receive
/// its path, but return artifact paths relative to it.
pub struct JobWorkspace {
    directory: TempDir,
}

impl JobWorkspace {
    pub fn new() -> Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("lumia-job-")
            .tempdir()
            .map_err(io_error)?;
        Ok(Self { directory })
    }

    pub fn path(&self) -> &Path {
        self.directory.path()
    }
}

/// A host-controlled operation session. It validates the installed manifest,
/// fills parameter defaults, starts asynchronous work, polls within the wall
/// time limit, and only copies validated outputs to user destinations.
pub struct ActiveJob<'a> {
    process: &'a mut PluginProcess,
    operation: PluginOperationDescriptor,
    request: JobRequest,
    started_at: Instant,
    terminal: Option<JobStatusResult>,
}

impl<'a> ActiveJob<'a> {
    pub fn start(
        process: &'a mut PluginProcess,
        manifest: &PluginManifest,
        mut request: JobRequest,
    ) -> Result<Self> {
        if process
            .negotiated_protocol_version()
            .is_none_or(|version| version < 4)
        {
            return Err(crate::PluginHostError::InvalidJob(
                "plugin did not negotiate protocol version 4 or newer".into(),
            ));
        }
        let operation = prepare_job_request(manifest, &mut request)?;
        let started: JobStartResult = process.start_job(&request)?;
        validate_job_start(&request, &started)?;
        Ok(Self {
            process,
            operation,
            request,
            started_at: Instant::now(),
            terminal: None,
        })
    }

    pub fn request(&self) -> &JobRequest {
        &self.request
    }

    pub fn status(&self) -> Option<&JobStatusResult> {
        self.terminal.as_ref()
    }

    pub fn poll(&mut self) -> Result<JobStatusResult> {
        if let Some(status) = &self.terminal {
            return Ok(status.clone());
        }
        let limit = Duration::from_secs(self.request.limits.max_wall_time_seconds);
        if self.started_at.elapsed() >= limit {
            self.process.terminate();
            return Err(crate::PluginHostError::JobTimeout {
                seconds: self.request.limits.max_wall_time_seconds,
            });
        }
        let status = self.process.job_status(&self.request.job_id)?;
        validate_job_status(&self.operation, &self.request, &status)?;
        if matches!(
            status.state,
            JobState::Succeeded | JobState::Failed | JobState::Cancelled
        ) {
            self.terminal = Some(status.clone());
        }
        Ok(status)
    }

    pub fn cancel(&mut self) -> Result<bool> {
        if self.terminal.is_some() {
            return Ok(false);
        }
        let params = JobCancelParams {
            job_id: self.request.job_id.clone(),
        };
        validate_cancel_request(&self.request, &params)?;
        Ok(self.process.cancel_job(&params.job_id)?.accepted)
    }

    /// Copy one previously validated output to a new user-selected path.
    /// The destination is written atomically and is never overwritten.
    pub fn copy_output(&self, artifact_id: &str, destination: &Path) -> Result<()> {
        let status = self
            .terminal
            .as_ref()
            .filter(|status| status.state == JobState::Succeeded)
            .ok_or_else(|| {
                crate::PluginHostError::InvalidJob(
                    "outputs are unavailable until a job succeeds".into(),
                )
            })?;
        let output = verified_output(status, artifact_id)?;
        copy_verified_output(&self.request.workspace_directory, output, destination)
    }
}

fn verified_output<'a>(status: &'a JobStatusResult, artifact_id: &str) -> Result<&'a JobOutput> {
    status
        .outputs
        .iter()
        .find(|output| output.artifact_id == artifact_id)
        .ok_or_else(|| {
            crate::PluginHostError::InvalidJob("requested output artifact is missing".into())
        })
}

fn io_error(error: io::Error) -> crate::PluginHostError {
    crate::PluginHostError::Io(error)
}

fn copy_verified_output(workspace: &Path, output: &JobOutput, destination: &Path) -> Result<()> {
    let source = workspace.join(&output.path);
    let workspace = std::fs::canonicalize(workspace).map_err(io_error)?;
    let metadata = std::fs::symlink_metadata(&source).map_err(io_error)?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() != output.byte_length
    {
        return Err(crate::PluginHostError::InvalidJob(
            "output changed after it was verified".into(),
        ));
    }
    let canonical_source = std::fs::canonicalize(&source).map_err(io_error)?;
    if !canonical_source.starts_with(&workspace) {
        return Err(crate::PluginHostError::InvalidJob(
            "output escaped its workspace before commit".into(),
        ));
    }
    let parent = destination.parent().ok_or_else(|| {
        crate::PluginHostError::InvalidJob("output destination has no parent".into())
    })?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(io_error)?;
    let mut source_file = File::open(canonical_source).map_err(io_error)?;
    io::copy(&mut source_file, temporary.as_file_mut()).map_err(io_error)?;
    temporary
        .persist_noclobber(destination)
        .map_err(|error| io_error(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumia_plugin_api::ArtifactRole;

    #[test]
    fn final_commit_is_atomic_and_never_overwrites_an_existing_file() {
        let workspace = tempfile::tempdir().unwrap();
        let output_path = workspace.path().join("result.bin");
        std::fs::write(&output_path, [1, 2, 3]).unwrap();
        let output = JobOutput {
            artifact_id: "result".into(),
            role: ArtifactRole::Result,
            path: "result.bin".into(),
            media_type: "image/png".into(),
            width: None,
            height: None,
            byte_length: 3,
        };
        let destination_dir = tempfile::tempdir().unwrap();
        let destination = destination_dir.path().join("user-copy.bin");

        copy_verified_output(workspace.path(), &output, &destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), [1, 2, 3]);

        std::fs::write(&destination, [9, 9]).unwrap();
        assert!(copy_verified_output(workspace.path(), &output, &destination).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), [9, 9]);
    }
}
