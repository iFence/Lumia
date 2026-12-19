use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};

use lumia_plugin_api::{
    validate_parameter_value, ArtifactRequirement, ArtifactRole, JobCancelParams, JobOutput,
    JobRequest, JobStage, JobStartResult, JobState, JobStatusResult, OperationParameterKind,
    PluginCapability, PluginManifest, PluginOperationDescriptor, PluginPermission,
};

use crate::{PluginHostError, Result};

const MAX_OPERATIONS: usize = 64;
const MAX_PARAMETERS: usize = 64;
const MAX_INPUTS: usize = 16;
const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_PARAMETERS_BYTES: usize = 64 * 1024;

pub fn validate_operations_manifest(manifest: &PluginManifest) -> Result<()> {
    let declares_capability = manifest
        .capabilities
        .contains(&PluginCapability::ImageOperations);
    if manifest.operations.is_empty() {
        return if declares_capability {
            Err(invalid("image_operations capability has no operations"))
        } else {
            Ok(())
        };
    }
    if !declares_capability {
        return Err(invalid(
            "manifest exposes operations without image_operations capability",
        ));
    }
    if manifest.operations.len() > MAX_OPERATIONS {
        return Err(invalid("operation count exceeds limit"));
    }

    let mut references = HashSet::new();
    for operation in &manifest.operations {
        validate_operation(manifest, operation)?;
        if !references.insert((operation.id.as_str(), operation.version)) {
            return Err(invalid("duplicate operation id and version"));
        }
    }
    Ok(())
}

pub fn prepare_job_request(
    manifest: &PluginManifest,
    request: &mut JobRequest,
) -> Result<PluginOperationDescriptor> {
    validate_operations_manifest(manifest)?;
    validate_identifier("job id", &request.job_id)?;
    let operation = manifest
        .operations
        .iter()
        .find(|operation| {
            operation.id == request.operation.id && operation.version == request.operation.version
        })
        .cloned()
        .ok_or_else(|| invalid("requested operation and version are not declared"))?;
    if request.stage == JobStage::Preview && !operation.supports_preview {
        return Err(invalid("operation does not support preview jobs"));
    }
    validate_workspace(&request.workspace_directory)?;
    validate_limits(request)?;
    validate_inputs(&operation, &request.inputs)?;
    prepare_parameters(&operation, &mut request.parameters)?;
    Ok(operation)
}

pub fn validate_job_start(request: &JobRequest, result: &JobStartResult) -> Result<()> {
    if result.job_id != request.job_id {
        return Err(invalid("job start returned a different job id"));
    }
    Ok(())
}

pub fn validate_job_status(
    operation: &PluginOperationDescriptor,
    request: &JobRequest,
    status: &JobStatusResult,
) -> Result<()> {
    if status.job_id != request.job_id {
        return Err(invalid("job status returned a different job id"));
    }
    if let Some(progress) = &status.progress {
        if progress
            .total
            .is_some_and(|total| progress.completed > total)
        {
            return Err(invalid("job progress exceeds its total"));
        }
        if progress
            .phase
            .as_ref()
            .is_some_and(|phase| phase.len() > 256)
        {
            return Err(invalid("job progress phase is too long"));
        }
    }

    match status.state {
        JobState::Succeeded => {
            if status.failure.is_some() || status.outputs.is_empty() {
                return Err(invalid(
                    "succeeded job must return outputs without a failure",
                ));
            }
            validate_outputs(operation, request, &status.outputs)
        }
        JobState::Failed => {
            let failure = status
                .failure
                .as_ref()
                .ok_or_else(|| invalid("failed job has no failure detail"))?;
            if failure.message.trim().is_empty() {
                return Err(invalid("job failure message is empty"));
            }
            if !status.outputs.is_empty() {
                return Err(invalid("failed job returned outputs"));
            }
            Ok(())
        }
        JobState::Queued | JobState::Running | JobState::Cancelled => {
            if status.failure.is_some() || !status.outputs.is_empty() {
                return Err(invalid("incomplete job returned terminal details"));
            }
            Ok(())
        }
    }
}

pub fn validate_cancel_request(request: &JobRequest, params: &JobCancelParams) -> Result<()> {
    if params.job_id != request.job_id {
        return Err(invalid("cancel request targets a different job"));
    }
    Ok(())
}

fn validate_operation(
    manifest: &PluginManifest,
    operation: &PluginOperationDescriptor,
) -> Result<()> {
    validate_identifier("operation id", &operation.id)?;
    if operation.version == 0 {
        return Err(invalid("operation version must be positive"));
    }
    validate_localized_text("operation title", &operation.title.fallback)?;
    validate_localized_text("operation description", &operation.description.fallback)?;
    if operation.parameters.len() > MAX_PARAMETERS {
        return Err(invalid("operation parameter count exceeds limit"));
    }
    for permission in [
        PluginPermission::ReadJobInput,
        PluginPermission::WriteJobWorkspace,
    ] {
        if !operation.required_permissions.contains(&permission) {
            return Err(invalid(
                "operation must declare read_job_input and write_job_workspace",
            ));
        }
    }
    for permission in &operation.required_permissions {
        if !manifest.permissions.contains(permission) {
            return Err(invalid(
                "operation requires a permission missing from the manifest",
            ));
        }
    }
    validate_artifact_requirements(&operation.inputs, true)?;
    validate_artifact_requirements(&operation.outputs, false)?;

    let mut names = HashSet::new();
    for parameter in &operation.parameters {
        validate_identifier("parameter name", &parameter.name)?;
        if !names.insert(parameter.name.as_str()) {
            return Err(invalid("duplicate operation parameter name"));
        }
        validate_parameter_kind(&parameter.kind)?;
    }
    Ok(())
}

fn validate_artifact_requirements(requirements: &[ArtifactRequirement], input: bool) -> Result<()> {
    if !requirements.iter().any(|requirement| {
        requirement.required
            && requirement.role
                == if input {
                    ArtifactRole::Source
                } else {
                    ArtifactRole::Result
                }
    }) {
        return Err(invalid(if input {
            "operation input must require a source artifact"
        } else {
            "operation output must require a result artifact"
        }));
    }
    for requirement in requirements {
        if requirement.media_types.is_empty() || requirement.media_types.len() > 64 {
            return Err(invalid("artifact media type list is empty or too large"));
        }
        if requirement
            .media_types
            .iter()
            .any(|media_type| !valid_media_type(media_type))
        {
            return Err(invalid("artifact media type is invalid"));
        }
    }
    Ok(())
}

fn validate_parameter_kind(kind: &OperationParameterKind) -> Result<()> {
    match kind {
        OperationParameterKind::Boolean { .. } => {}
        OperationParameterKind::Integer {
            default,
            min,
            max,
            step,
        } => {
            if min > max || *step == Some(0) {
                return Err(invalid("integer parameter bounds are invalid"));
            }
            if default.is_some_and(|value| value < *min || value > *max) {
                return Err(invalid("integer parameter default is out of range"));
            }
        }
        OperationParameterKind::Number {
            default,
            min,
            max,
            step,
        } => {
            if !min.is_finite()
                || !max.is_finite()
                || min > max
                || step.is_some_and(|step| !step.is_finite() || step <= 0.0)
            {
                return Err(invalid("number parameter bounds are invalid"));
            }
            if default.is_some_and(|value| !value.is_finite() || value < *min || value > *max) {
                return Err(invalid("number parameter default is out of range"));
            }
        }
        OperationParameterKind::Text {
            default,
            max_length,
            ..
        } => {
            if *max_length == 0 || *max_length as usize > MAX_TEXT_BYTES {
                return Err(invalid("text parameter length is invalid"));
            }
            if default
                .as_ref()
                .is_some_and(|value| value.chars().count() > *max_length as usize)
            {
                return Err(invalid("text parameter default is too long"));
            }
        }
        OperationParameterKind::Choice { default, options } => {
            if options.is_empty() || options.len() > 128 {
                return Err(invalid("choice parameter option count is invalid"));
            }
            let values = options
                .iter()
                .map(|option| option.value.as_str())
                .collect::<HashSet<_>>();
            if values.len() != options.len()
                || options.iter().any(|option| option.value.is_empty())
                || default
                    .as_deref()
                    .is_some_and(|value| !values.contains(value))
            {
                return Err(invalid("choice parameter options are invalid"));
            }
        }
    }
    Ok(())
}

fn prepare_parameters(
    operation: &PluginOperationDescriptor,
    parameters: &mut serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    let descriptors = operation
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter))
        .collect::<HashMap<_, _>>();
    if parameters
        .keys()
        .any(|name| !descriptors.contains_key(name.as_str()))
    {
        return Err(invalid("job contains an undeclared parameter"));
    }
    for parameter in &operation.parameters {
        if let Some(value) = parameters.get(&parameter.name) {
            if !validate_parameter_value(&parameter.kind, value) {
                return Err(invalid(format!(
                    "parameter {} has an invalid value",
                    parameter.name
                )));
            }
        } else if parameter.required {
            return Err(invalid(format!(
                "required parameter {} is missing",
                parameter.name
            )));
        } else if let Some(default) = parameter.kind.default_value() {
            parameters.insert(parameter.name.clone(), default);
        }
    }
    let bytes = serde_json::to_vec(parameters)
        .map_err(PluginHostError::Serialize)?
        .len();
    if bytes > MAX_PARAMETERS_BYTES {
        return Err(invalid("job parameters exceed the host size limit"));
    }
    Ok(())
}

fn validate_inputs(
    operation: &PluginOperationDescriptor,
    inputs: &[lumia_plugin_api::JobInput],
) -> Result<()> {
    if inputs.is_empty() || inputs.len() > MAX_INPUTS {
        return Err(invalid("job input count is invalid"));
    }
    let mut handles = HashSet::new();
    for input in inputs {
        validate_identifier("input handle", &input.handle)?;
        if !handles.insert(input.handle.as_str())
            || !input.path.is_file()
            || !valid_media_type(&input.media_type)
            || input.width == Some(0)
            || input.height == Some(0)
        {
            return Err(invalid("job input metadata is invalid"));
        }
        if input.byte_length.is_some_and(|length| {
            std::fs::metadata(&input.path)
                .map(|metadata| metadata.len() != length)
                .unwrap_or(true)
        }) {
            return Err(invalid("job input byte length does not match the file"));
        }
        if !operation.inputs.iter().any(|requirement| {
            requirement.role == input.role
                && requirement
                    .media_types
                    .iter()
                    .any(|allowed| media_type_matches(allowed, &input.media_type))
        }) {
            return Err(invalid("job input role or media type is not accepted"));
        }
    }
    for requirement in &operation.inputs {
        if requirement.required && !inputs.iter().any(|input| input.role == requirement.role) {
            return Err(invalid("a required job input role is missing"));
        }
    }
    Ok(())
}

fn validate_outputs(
    operation: &PluginOperationDescriptor,
    request: &JobRequest,
    outputs: &[JobOutput],
) -> Result<()> {
    if outputs.len() > MAX_INPUTS {
        return Err(invalid("job returned too many outputs"));
    }
    let workspace = std::fs::canonicalize(&request.workspace_directory)
        .map_err(|_| invalid("job workspace is unavailable"))?;
    let mut artifact_ids = HashSet::new();
    for output in outputs {
        validate_identifier("output artifact id", &output.artifact_id)?;
        if !artifact_ids.insert(output.artifact_id.as_str())
            || !relative_output_path(&output.path)
            || !valid_media_type(&output.media_type)
            || output.width == Some(0)
            || output.height == Some(0)
            || output.byte_length > request.limits.max_output_bytes
            || !operation.outputs.iter().any(|requirement| {
                requirement.role == output.role
                    && requirement
                        .media_types
                        .iter()
                        .any(|allowed| media_type_matches(allowed, &output.media_type))
            })
        {
            return Err(invalid("job output metadata is invalid"));
        }
        let candidate = workspace.join(&output.path);
        let metadata = std::fs::symlink_metadata(&candidate)
            .map_err(|_| invalid("job output file is unavailable"))?;
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() != output.byte_length
        {
            return Err(invalid("job output is not a bounded regular file"));
        }
        let canonical = std::fs::canonicalize(&candidate)
            .map_err(|_| invalid("job output cannot be resolved"))?;
        if !canonical.starts_with(&workspace) {
            return Err(invalid("job output escapes its workspace"));
        }
    }
    Ok(())
}

fn validate_workspace(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(invalid(
            "job workspace must be an existing absolute directory",
        ));
    }
    Ok(())
}

fn validate_limits(request: &JobRequest) -> Result<()> {
    if request.limits.max_output_bytes == 0 || request.limits.max_wall_time_seconds == 0 {
        return Err(invalid("job limits must be positive"));
    }
    Ok(())
}

fn relative_output_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn validate_identifier(kind: &str, value: &str) -> Result<()> {
    let valid = !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(invalid(format!("{kind} is invalid")))
    }
}

fn validate_localized_text(kind: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 1024 {
        Err(invalid(format!("{kind} is empty or too long")))
    } else {
        Ok(())
    }
}

fn valid_media_type(value: &str) -> bool {
    let Some((top, subtype)) = value.split_once('/') else {
        return false;
    };
    !top.is_empty()
        && !subtype.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'+' | b'-' | b'*')
        })
}

fn media_type_matches(pattern: &str, concrete: &str) -> bool {
    pattern == concrete
        || pattern == "*/*"
        || pattern.split_once('/').is_some_and(|(top, subtype)| {
            subtype == "*" && concrete.starts_with(&format!("{top}/"))
        })
}

fn invalid(message: impl Into<String>) -> PluginHostError {
    PluginHostError::InvalidJob(message.into())
}
