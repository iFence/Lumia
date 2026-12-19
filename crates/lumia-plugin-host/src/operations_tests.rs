use std::collections::BTreeMap;
use std::path::PathBuf;

use lumia_plugin_api::{
    ArtifactRequirement, ArtifactRole, JobFailure, JobFailureKind, JobInput, JobOutput,
    JobProgress, JobRequest, JobResourceLimits, JobStage, JobState, JobStatusResult, LocalizedText,
    OperationParameter, OperationParameterKind, OperationReference, PluginCapability,
    PluginManifest, PluginOperationDescriptor, PluginPermission,
};
use serde_json::{json, Map};

use crate::{prepare_job_request, validate_job_status, validate_operations_manifest};

fn text(value: &str) -> LocalizedText {
    LocalizedText {
        fallback: value.into(),
        translations: BTreeMap::new(),
    }
}

fn operation() -> PluginOperationDescriptor {
    PluginOperationDescriptor {
        id: "example.optimize".into(),
        version: 1,
        title: text("Optimize"),
        description: text("Write an optimized copy"),
        parameters: vec![OperationParameter {
            name: "quality".into(),
            label: text("Quality"),
            description: None,
            required: false,
            kind: OperationParameterKind::Integer {
                default: Some(80),
                min: 1,
                max: 100,
                step: Some(1),
            },
        }],
        inputs: vec![ArtifactRequirement {
            role: ArtifactRole::Source,
            media_types: vec!["image/*".into()],
            required: true,
        }],
        outputs: vec![ArtifactRequirement {
            role: ArtifactRole::Result,
            media_types: vec!["image/png".into()],
            required: true,
        }],
        supports_preview: true,
        cancellable: true,
        required_permissions: vec![
            PluginPermission::ReadJobInput,
            PluginPermission::WriteJobWorkspace,
        ],
    }
}

fn manifest() -> PluginManifest {
    PluginManifest {
        id: "example.plugin".into(),
        name: "Example".into(),
        version: "1.0.0".into(),
        entry: PathBuf::from("plugin"),
        capabilities: vec![PluginCapability::ImageOperations],
        permissions: vec![
            PluginPermission::ReadJobInput,
            PluginPermission::WriteJobWorkspace,
        ],
        supported_inputs: Vec::new(),
        supported_extensions: Vec::new(),
        supported_outputs: vec!["image/png".into()],
        operations: vec![operation()],
        contributions: Default::default(),
        assets: Vec::new(),
    }
}

fn request(directory: &tempfile::TempDir, input: PathBuf) -> JobRequest {
    let workspace = directory.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    JobRequest {
        job_id: "job-1".into(),
        operation: OperationReference {
            id: "example.optimize".into(),
            version: 1,
        },
        stage: JobStage::Preview,
        inputs: vec![JobInput {
            handle: "source".into(),
            role: ArtifactRole::Source,
            path: input,
            media_type: "image/jpeg".into(),
            width: Some(640),
            height: Some(480),
            byte_length: Some(3),
        }],
        workspace_directory: workspace,
        parameters: Map::new(),
        limits: JobResourceLimits::default(),
    }
}

#[test]
fn operation_manifest_checks_declared_permissions() {
    validate_operations_manifest(&manifest()).unwrap();

    let mut missing = manifest();
    missing
        .permissions
        .retain(|permission| !matches!(permission, PluginPermission::WriteJobWorkspace));
    assert!(validate_operations_manifest(&missing).is_err());
}

#[test]
fn job_preparation_fills_defaults_and_rejects_unknown_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("source.jpg");
    std::fs::write(&input, [1, 2, 3]).unwrap();
    let mut request = request(&directory, input);

    prepare_job_request(&manifest(), &mut request).unwrap();
    assert_eq!(request.parameters.get("quality"), Some(&json!(80)));

    request
        .parameters
        .insert("image_pixels".into(), json!([1, 2, 3]));
    assert!(prepare_job_request(&manifest(), &mut request).is_err());
}

#[test]
fn successful_jobs_must_return_regular_files_inside_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("source.jpg");
    std::fs::write(&input, [1, 2, 3]).unwrap();
    let mut request = request(&directory, input);
    let descriptor = prepare_job_request(&manifest(), &mut request).unwrap();
    std::fs::write(request.workspace_directory.join("out.png"), [4, 5, 6, 7]).unwrap();

    let valid = JobStatusResult {
        job_id: "job-1".into(),
        state: JobState::Succeeded,
        progress: Some(JobProgress {
            completed: 1,
            total: Some(1),
            phase: Some("encoding".into()),
        }),
        outputs: vec![JobOutput {
            artifact_id: "result".into(),
            role: ArtifactRole::Result,
            path: PathBuf::from("out.png"),
            media_type: "image/png".into(),
            width: Some(640),
            height: Some(480),
            byte_length: 4,
        }],
        failure: None,
    };
    validate_job_status(&descriptor, &request, &valid).unwrap();

    let mut escaped = valid.clone();
    escaped.outputs[0].path = PathBuf::from("../out.png");
    assert!(validate_job_status(&descriptor, &request, &escaped).is_err());

    let mut absolute = valid;
    absolute.outputs[0].path = request.workspace_directory.join("out.png");
    assert!(validate_job_status(&descriptor, &request, &absolute).is_err());
}

#[test]
fn failed_jobs_preserve_a_stable_failure_category() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("source.jpg");
    std::fs::write(&input, [1, 2, 3]).unwrap();
    let mut request = request(&directory, input);
    let descriptor = prepare_job_request(&manifest(), &mut request).unwrap();
    let status = JobStatusResult {
        job_id: "job-1".into(),
        state: JobState::Failed,
        progress: None,
        outputs: Vec::new(),
        failure: Some(JobFailure {
            kind: JobFailureKind::ModelUnavailable,
            message: "model is not installed".into(),
            retryable: false,
        }),
    };
    validate_job_status(&descriptor, &request, &status).unwrap();
}
