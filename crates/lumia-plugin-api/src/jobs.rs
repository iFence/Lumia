use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{ArtifactRole, OperationParameterKind, PluginOperationDescriptor};

pub const PLUGIN_OPERATIONS_METHOD: &str = "plugin.operations";
pub const JOB_START_METHOD: &str = "job.start";
pub const JOB_STATUS_METHOD: &str = "job.status";
pub const JOB_CANCEL_METHOD: &str = "job.cancel";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationReference {
    pub id: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationsResult {
    pub operations: Vec<PluginOperationDescriptor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStage {
    Preview,
    Final,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobInput {
    pub handle: String,
    pub role: ArtifactRole,
    pub path: PathBuf,
    pub media_type: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub byte_length: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResourceLimits {
    pub max_output_bytes: u64,
    pub max_wall_time_seconds: u64,
}

impl Default for JobResourceLimits {
    fn default() -> Self {
        Self {
            max_output_bytes: 512 * 1024 * 1024,
            max_wall_time_seconds: 30 * 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobRequest {
    pub job_id: String,
    pub operation: OperationReference,
    pub stage: JobStage,
    pub inputs: Vec<JobInput>,
    /// A host-owned job directory. The plugin may write only below this path.
    pub workspace_directory: PathBuf,
    #[serde(default)]
    pub parameters: Map<String, Value>,
    pub limits: JobResourceLimits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobStartResult {
    pub job_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobProgress {
    pub completed: u64,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub phase: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobFailureKind {
    InvalidInput,
    InvalidParameters,
    UnsupportedOperation,
    ResourceLimit,
    ModelUnavailable,
    AuthenticationRequired,
    QuotaExceeded,
    PluginFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobFailure {
    pub kind: JobFailureKind,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobOutput {
    pub artifact_id: String,
    pub role: ArtifactRole,
    /// Always relative to the requested workspace directory.
    pub path: PathBuf,
    pub media_type: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub byte_length: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStatusParams {
    pub job_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStatusResult {
    pub job_id: String,
    pub state: JobState,
    #[serde(default)]
    pub progress: Option<JobProgress>,
    #[serde(default)]
    pub outputs: Vec<JobOutput>,
    #[serde(default)]
    pub failure: Option<JobFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobCancelParams {
    pub job_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobCancelResult {
    pub job_id: String,
    pub accepted: bool,
}

pub fn validate_parameter_value(kind: &OperationParameterKind, value: &Value) -> bool {
    match (kind, value) {
        (OperationParameterKind::Boolean { .. }, Value::Bool(_)) => true,
        (OperationParameterKind::Integer { min, max, step, .. }, Value::Number(number)) => {
            let Some(value) = number.as_i64() else {
                return false;
            };
            value >= *min
                && value <= *max
                && step.is_none_or(|step| {
                    step > 0
                        && value.checked_sub(*min).is_some_and(|difference| {
                            i64::try_from(step)
                                .ok()
                                .is_some_and(|step| difference % step == 0)
                        })
                })
        }
        (OperationParameterKind::Number { min, max, step, .. }, Value::Number(number)) => {
            number.as_f64().is_some_and(|value| {
                value.is_finite()
                    && value >= *min
                    && value <= *max
                    && step.is_none_or(|step| step > 0.0)
            })
        }
        (OperationParameterKind::Text { max_length, .. }, Value::String(value)) => {
            value.chars().count() <= *max_length as usize
        }
        (OperationParameterKind::Choice { options, .. }, Value::String(value)) => {
            options.iter().any(|option| option.value == *value)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parameter_validation_rejects_wrong_types_and_out_of_range_values() {
        let integer = OperationParameterKind::Integer {
            default: None,
            min: 1,
            max: 100,
            step: Some(5),
        };
        assert!(validate_parameter_value(&integer, &json!(1)));
        assert!(validate_parameter_value(&integer, &json!(96)));
        assert!(!validate_parameter_value(&integer, &json!(0)));
        assert!(!validate_parameter_value(&integer, &json!(97)));
        assert!(!validate_parameter_value(&integer, &json!("80")));

        let text = OperationParameterKind::Text {
            default: None,
            max_length: 8,
            multiline: false,
        };
        assert!(validate_parameter_value(&text, &json!("short")));
        assert!(!validate_parameter_value(&text, &json!("too long value")));
    }

    #[test]
    fn failed_jobs_carry_stable_non_provider_specific_categories() {
        let status = JobStatusResult {
            job_id: "job-1".into(),
            state: JobState::Failed,
            progress: None,
            outputs: Vec::new(),
            failure: Some(JobFailure {
                kind: JobFailureKind::QuotaExceeded,
                message: "provider quota exhausted".into(),
                retryable: false,
            }),
        };
        let value = serde_json::to_value(status).unwrap();
        assert_eq!(value["state"], "failed");
        assert_eq!(value["failure"]["kind"], "quota_exceeded");
    }
}
