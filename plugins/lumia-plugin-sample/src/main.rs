use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use lumia_plugin_api::{
    ArtifactRequirement, ArtifactRole, CapabilitiesResult, InitializeResult, JobCancelParams,
    JobCancelResult, JobFailure, JobFailureKind, JobOutput, JobRequest, JobStartResult, JobState,
    JobStatusParams, JobStatusResult, JsonRpcRequest, JsonRpcResponse, LocalizedText,
    OperationsResult, PluginCapability, PluginManifest, PluginOperationDescriptor,
    PluginPermission, RpcId, JOB_CANCEL_METHOD, JOB_START_METHOD, JOB_STATUS_METHOD,
    PLUGIN_OPERATIONS_METHOD, PROTOCOL_VERSION,
};
use serde_json::json;

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut plugin = SamplePlugin::default();

    for line in stdin.lock().lines() {
        let response = match line {
            Ok(line) => plugin.handle_line(&line),
            Err(error) => {
                let _ = writeln!(io::stderr(), "failed to read request: {error}");
                break;
            }
        };
        if let Ok(serialized) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{serialized}");
            let _ = stdout.flush();
        }
    }
}

#[derive(Default)]
struct SamplePlugin {
    jobs: HashMap<String, JobStatusResult>,
}

impl SamplePlugin {
    fn handle_line(&mut self, line: &str) -> JsonRpcResponse {
        let request: JsonRpcRequest = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(error) => {
                return JsonRpcResponse::error(
                    RpcId::Number(0),
                    -32700,
                    format!("parse error: {error}"),
                );
            }
        };

        match request.method.as_str() {
            "plugin.initialize" => JsonRpcResponse::result(
                request.id,
                json!(InitializeResult {
                    protocol_version: PROTOCOL_VERSION,
                    manifest: manifest(),
                }),
            ),
            "plugin.capabilities" => JsonRpcResponse::result(
                request.id,
                json!(CapabilitiesResult {
                    capabilities: manifest().capabilities,
                }),
            ),
            PLUGIN_OPERATIONS_METHOD => JsonRpcResponse::result(
                request.id,
                json!(OperationsResult {
                    operations: manifest().operations,
                }),
            ),
            "image.probe" => JsonRpcResponse::result(
                request.id,
                json!({
                    "can_decode": false,
                    "format_name": null,
                    "width": null,
                    "height": null,
                    "is_hdr": false
                }),
            ),
            JOB_START_METHOD => self.start_job(request),
            JOB_STATUS_METHOD => self.job_status(request),
            JOB_CANCEL_METHOD => self.cancel_job(request),
            "plugin.shutdown" => {
                JsonRpcResponse::result(request.id, json!(lumia_plugin_api::EmptyResult::default()))
            }
            method => {
                JsonRpcResponse::error(request.id, -32601, format!("unknown method: {method}"))
            }
        }
    }

    fn start_job(&mut self, request: JsonRpcRequest) -> JsonRpcResponse {
        let job: JobRequest = match serde_json::from_value(request.params) {
            Ok(job) => job,
            Err(error) => {
                return JsonRpcResponse::error(
                    request.id,
                    -32602,
                    format!("invalid job request: {error}"),
                );
            }
        };
        let status = self.execute_copy(&job);
        self.jobs.insert(job.job_id.clone(), status);
        JsonRpcResponse::result(request.id, json!(JobStartResult { job_id: job.job_id }))
    }

    fn job_status(&self, request: JsonRpcRequest) -> JsonRpcResponse {
        let params: JobStatusParams = match serde_json::from_value(request.params) {
            Ok(params) => params,
            Err(error) => {
                return JsonRpcResponse::error(
                    request.id,
                    -32602,
                    format!("invalid status request: {error}"),
                );
            }
        };
        match self.jobs.get(&params.job_id) {
            Some(status) => JsonRpcResponse::result(request.id, json!(status)),
            None => JsonRpcResponse::error(request.id, -32040, "unknown job id"),
        }
    }

    fn cancel_job(&self, request: JsonRpcRequest) -> JsonRpcResponse {
        let params: JobCancelParams = match serde_json::from_value(request.params) {
            Ok(params) => params,
            Err(error) => {
                return JsonRpcResponse::error(
                    request.id,
                    -32602,
                    format!("invalid cancel request: {error}"),
                );
            }
        };
        JsonRpcResponse::result(
            request.id,
            json!(JobCancelResult {
                job_id: params.job_id,
                accepted: false,
            }),
        )
    }

    fn execute_copy(&self, job: &JobRequest) -> JobStatusResult {
        let Some(source) = job
            .inputs
            .iter()
            .find(|input| input.role == ArtifactRole::Source)
        else {
            return failed(job, "job has no source input");
        };
        let extension = source
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                !extension.is_empty() && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
            .unwrap_or("bin");
        let relative = PathBuf::from(format!("result.{extension}"));
        let destination = job.workspace_directory.join(&relative);
        let bytes = match std::fs::copy(&source.path, &destination) {
            Ok(bytes) => bytes,
            Err(error) => return failed(job, &format!("copy failed: {error}")),
        };
        JobStatusResult {
            job_id: job.job_id.clone(),
            state: JobState::Succeeded,
            progress: None,
            outputs: vec![JobOutput {
                artifact_id: "result".into(),
                role: ArtifactRole::Result,
                path: relative,
                media_type: source.media_type.clone(),
                width: source.width,
                height: source.height,
                byte_length: bytes,
            }],
            failure: None,
        }
    }
}

fn failed(job: &JobRequest, message: &str) -> JobStatusResult {
    JobStatusResult {
        job_id: job.job_id.clone(),
        state: JobState::Failed,
        progress: None,
        outputs: Vec::new(),
        failure: Some(JobFailure {
            kind: JobFailureKind::InvalidInput,
            message: message.into(),
            retryable: false,
        }),
    }
}

fn localized(fallback: &str) -> LocalizedText {
    LocalizedText {
        fallback: fallback.into(),
        translations: Default::default(),
    }
}

fn manifest() -> PluginManifest {
    PluginManifest {
        id: "lumia.sample".to_string(),
        name: "Lumia Sample Plugin".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        entry: "lumia-plugin-sample".into(),
        capabilities: vec![PluginCapability::Probe, PluginCapability::ImageOperations],
        permissions: vec![
            PluginPermission::ReadInputPath,
            PluginPermission::WriteTemporaryOutput,
            PluginPermission::ReadJobInput,
            PluginPermission::WriteJobWorkspace,
        ],
        supported_inputs: vec!["image/png".to_string(), "image/jpeg".to_string()],
        supported_extensions: vec!["png".to_string(), "jpg".to_string(), "jpeg".to_string()],
        supported_outputs: vec!["image/png".to_string(), "image/jpeg".to_string()],
        operations: vec![PluginOperationDescriptor {
            id: "lumia.sample.copy".into(),
            version: 1,
            title: localized("Copy image"),
            description: localized("Copy an image into the host-owned job workspace."),
            parameters: Vec::new(),
            inputs: vec![ArtifactRequirement {
                role: ArtifactRole::Source,
                media_types: vec!["image/*".into()],
                required: true,
            }],
            outputs: vec![ArtifactRequirement {
                role: ArtifactRole::Result,
                media_types: vec!["image/*".into()],
                required: true,
            }],
            supports_preview: true,
            cancellable: false,
            required_permissions: vec![
                PluginPermission::ReadJobInput,
                PluginPermission::WriteJobWorkspace,
            ],
        }],
        contributions: Default::default(),
        assets: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumia_plugin_api::{
        ArtifactRole, JobInput, JobResourceLimits, JobStage, OperationReference,
    };
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn operation_job_round_trips_through_json_rpc() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("lumia-sample-plugin-{nonce}"));
        let workspace = root.join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let input = root.join("source.jpg");
        std::fs::write(&input, [1, 2, 3]).unwrap();

        let mut plugin = SamplePlugin::default();
        let operations = request(1, PLUGIN_OPERATIONS_METHOD, json!({}));
        let response = plugin.handle_line(&operations);
        let result: OperationsResult = serde_json::from_value(response.result.unwrap()).unwrap();
        assert_eq!(result.operations[0].id, "lumia.sample.copy");

        let job = JobRequest {
            job_id: "job-1".into(),
            operation: OperationReference {
                id: "lumia.sample.copy".into(),
                version: 1,
            },
            stage: JobStage::Final,
            inputs: vec![JobInput {
                handle: "source".into(),
                role: ArtifactRole::Source,
                path: input,
                media_type: "image/jpeg".into(),
                width: Some(20),
                height: Some(10),
                byte_length: Some(3),
            }],
            workspace_directory: workspace.clone(),
            parameters: Default::default(),
            limits: JobResourceLimits::default(),
        };
        let start = plugin.handle_line(&request(2, JOB_START_METHOD, json!(job)));
        assert!(start.error.is_none());
        let status =
            plugin.handle_line(&request(3, JOB_STATUS_METHOD, json!({ "job_id": "job-1" })));
        let status: JobStatusResult = serde_json::from_value(status.result.unwrap()).unwrap();
        assert_eq!(status.state, JobState::Succeeded);
        assert_eq!(
            std::fs::read(workspace.join(&status.outputs[0].path)).unwrap(),
            [1, 2, 3]
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    fn request(id: u64, method: &str, params: serde_json::Value) -> String {
        serde_json::to_string(&JsonRpcRequest::new(RpcId::Number(id), method, params)).unwrap()
    }
}
