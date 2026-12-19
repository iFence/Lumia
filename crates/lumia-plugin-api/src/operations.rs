use serde::{Deserialize, Serialize};

use super::{LocalizedText, PluginPermission};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginOperationDescriptor {
    pub id: String,
    pub version: u32,
    pub title: LocalizedText,
    pub description: LocalizedText,
    #[serde(default)]
    pub parameters: Vec<OperationParameter>,
    #[serde(default)]
    pub inputs: Vec<ArtifactRequirement>,
    #[serde(default)]
    pub outputs: Vec<ArtifactRequirement>,
    #[serde(default)]
    pub supports_preview: bool,
    #[serde(default = "default_cancellable")]
    pub cancellable: bool,
    /// Permissions exercised by this operation, in addition to the manifest's
    /// global declaration. Hosts use this for consent and policy decisions.
    #[serde(default)]
    pub required_permissions: Vec<PluginPermission>,
}

fn default_cancellable() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactRequirement {
    pub role: ArtifactRole,
    #[serde(default)]
    pub media_types: Vec<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactRole {
    Source,
    Mask,
    Reference,
    Result,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationParameter {
    pub name: String,
    pub label: LocalizedText,
    #[serde(default)]
    pub description: Option<LocalizedText>,
    #[serde(default)]
    pub required: bool,
    pub kind: OperationParameterKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OperationParameterKind {
    Boolean {
        default: bool,
    },
    Integer {
        default: Option<i64>,
        min: i64,
        max: i64,
        #[serde(default)]
        step: Option<u64>,
    },
    Number {
        default: Option<f64>,
        min: f64,
        max: f64,
        #[serde(default)]
        step: Option<f64>,
    },
    Text {
        default: Option<String>,
        max_length: u32,
        #[serde(default)]
        multiline: bool,
    },
    Choice {
        default: Option<String>,
        options: Vec<OperationChoice>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationChoice {
    pub value: String,
    pub label: LocalizedText,
}

impl OperationParameterKind {
    pub fn default_value(&self) -> Option<serde_json::Value> {
        match self {
            Self::Boolean { default } => Some((*default).into()),
            Self::Integer { default, .. } => default.map(Into::into),
            Self::Number { default, .. } => default.and_then(|value| {
                serde_json::Number::from_f64(value).map(serde_json::Value::Number)
            }),
            Self::Text { default, .. } => default.clone().map(Into::into),
            Self::Choice { default, .. } => default.clone().map(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> LocalizedText {
        LocalizedText {
            fallback: value.to_string(),
            translations: Default::default(),
        }
    }

    #[test]
    fn operation_descriptors_are_vendor_neutral_and_serializable() {
        let descriptor = PluginOperationDescriptor {
            id: "example.optimize".into(),
            version: 2,
            title: text("Optimize"),
            description: text("Create an optimized copy"),
            parameters: vec![OperationParameter {
                name: "quality".into(),
                label: text("Quality"),
                description: None,
                required: false,
                kind: OperationParameterKind::Integer {
                    default: Some(82),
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
                media_types: vec!["image/*".into()],
                required: true,
            }],
            supports_preview: true,
            cancellable: true,
            required_permissions: vec![
                PluginPermission::ReadJobInput,
                PluginPermission::WriteJobWorkspace,
            ],
        };

        let value = serde_json::to_value(&descriptor).unwrap();
        assert_eq!(value["id"], "example.optimize");
        assert_eq!(value["parameters"][0]["kind"]["type"], "integer");
        assert_eq!(value["inputs"][0]["role"], "source");
        assert!(!value.to_string().contains("cloud_ai"));
    }
}
