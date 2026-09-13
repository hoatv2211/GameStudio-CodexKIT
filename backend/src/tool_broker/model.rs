use crate::state::AppError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;

pub const MAX_TOOL_ARGUMENT_BYTES: usize = 512 * 1024;
pub const MAX_WRITE_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_PATH_BYTES: usize = 4096;
pub const MAX_LIST_DEPTH: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolName {
    ListProjectFiles,
    ReadProjectText,
    WriteProjectText,
    RunProjectCheck,
}

impl ToolName {
    pub fn from_provider_name(value: &str) -> Result<Self, AppError> {
        match value {
            "list_project_files" => Ok(Self::ListProjectFiles),
            "read_project_text" => Ok(Self::ReadProjectText),
            "write_project_text" => Ok(Self::WriteProjectText),
            "run_project_check" => Ok(Self::RunProjectCheck),
            _ => Err(AppError::new(
                "tool_unknown",
                "The provider requested an unsupported tool.",
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ListProjectFiles => "list_project_files",
            Self::ReadProjectText => "read_project_text",
            Self::WriteProjectText => "write_project_text",
            Self::RunProjectCheck => "run_project_check",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListProjectFilesArgs {
    pub prefix: Option<String>,
    pub depth: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadProjectTextArgs {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriteProjectTextArgs {
    pub path: String,
    pub content: String,
    pub expected_sha256: Option<String>,
    pub create_only: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckId {
    GitStatus,
    CargoTestWorkspace,
    PythonUnittest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunProjectCheckArgs {
    pub check_id: CheckId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    ListProjectFiles(ListProjectFilesArgs),
    ReadProjectText(ReadProjectTextArgs),
    WriteProjectText(WriteProjectTextArgs),
    RunProjectCheck(RunProjectCheckArgs),
}

impl ToolCall {
    pub fn parse(name: &str, arguments_json: &str) -> Result<Self, AppError> {
        if arguments_json.len() > MAX_TOOL_ARGUMENT_BYTES {
            return Err(AppError::new(
                "tool_arguments_too_large",
                "Tool arguments exceed the allowed size.",
            ));
        }
        let name = ToolName::from_provider_name(name)?;
        match name {
            ToolName::ListProjectFiles => {
                let mut arguments: ListProjectFilesArgs = decode(arguments_json)?;
                arguments.prefix = match arguments.prefix {
                    Some(prefix) => normalize_relative_path(&prefix, true)?,
                    None => None,
                };
                if matches!(arguments.depth, Some(0))
                    || arguments.depth.is_some_and(|depth| depth > MAX_LIST_DEPTH)
                {
                    return Err(AppError::new(
                        "tool_arguments_invalid",
                        "The requested list depth is outside the allowed range.",
                    ));
                }
                Ok(Self::ListProjectFiles(arguments))
            }
            ToolName::ReadProjectText => {
                let mut arguments: ReadProjectTextArgs = decode(arguments_json)?;
                arguments.path = normalize_relative_path(&arguments.path, false)?
                    .expect("non-empty paths are required");
                Ok(Self::ReadProjectText(arguments))
            }
            ToolName::WriteProjectText => {
                let mut arguments: WriteProjectTextArgs = decode(arguments_json)?;
                arguments.path = normalize_relative_path(&arguments.path, false)?
                    .expect("non-empty paths are required");
                if arguments.content.len() > MAX_WRITE_TEXT_BYTES {
                    return Err(AppError::new(
                        "tool_arguments_too_large",
                        "Write content exceeds the allowed size.",
                    ));
                }
                let has_expected_hash = arguments.expected_sha256.is_some();
                let create_only = arguments.create_only == Some(true);
                if has_expected_hash == create_only || arguments.create_only == Some(false) {
                    return Err(AppError::new(
                        "tool_write_guard_invalid",
                        "A write requires exactly one valid concurrency guard.",
                    ));
                }
                if let Some(hash) = arguments.expected_sha256.as_mut() {
                    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                        return Err(AppError::new(
                            "tool_write_hash_invalid",
                            "The expected file hash is invalid.",
                        ));
                    }
                    hash.make_ascii_lowercase();
                }
                Ok(Self::WriteProjectText(arguments))
            }
            ToolName::RunProjectCheck => Ok(Self::RunProjectCheck(decode(arguments_json)?)),
        }
    }

    pub fn name(&self) -> ToolName {
        match self {
            Self::ListProjectFiles(_) => ToolName::ListProjectFiles,
            Self::ReadProjectText(_) => ToolName::ReadProjectText,
            Self::WriteProjectText(_) => ToolName::WriteProjectText,
            Self::RunProjectCheck(_) => ToolName::RunProjectCheck,
        }
    }

    pub fn normalized_arguments(&self) -> Value {
        match self {
            Self::ListProjectFiles(arguments) => {
                serde_json::to_value(arguments).expect("tool arguments serialize")
            }
            Self::ReadProjectText(arguments) => {
                serde_json::to_value(arguments).expect("tool arguments serialize")
            }
            Self::WriteProjectText(arguments) => {
                serde_json::to_value(arguments).expect("tool arguments serialize")
            }
            Self::RunProjectCheck(arguments) => {
                serde_json::to_value(arguments).expect("tool arguments serialize")
            }
        }
    }

    pub fn target_paths(&self) -> Vec<String> {
        match self {
            Self::ListProjectFiles(arguments) => arguments.prefix.clone().into_iter().collect(),
            Self::ReadProjectText(arguments) => vec![arguments.path.clone()],
            Self::WriteProjectText(arguments) => vec![arguments.path.clone()],
            Self::RunProjectCheck(_) => Vec::new(),
        }
    }
}

fn decode<T>(arguments_json: &str) -> Result<T, AppError>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_str(arguments_json).map_err(|_| {
        AppError::new(
            "tool_arguments_invalid",
            "Tool arguments do not match the required schema.",
        )
    })
}

fn normalize_relative_path(value: &str, allow_root: bool) -> Result<Option<String>, AppError> {
    if value.len() > MAX_PATH_BYTES || value.chars().any(char::is_control) {
        return Err(AppError::new(
            "tool_path_invalid",
            "The project-relative path is invalid.",
        ));
    }
    let slash_path = value.replace('\\', "/");
    if slash_path.starts_with('/')
        || slash_path.starts_with("//")
        || slash_path.contains(':')
        || slash_path.split('/').any(|part| part == "..")
    {
        return Err(AppError::new(
            "tool_path_invalid",
            "The project-relative path is invalid.",
        ));
    }
    let normalized = slash_path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/");
    if normalized.is_empty() {
        if allow_root {
            Ok(None)
        } else {
            Err(AppError::new(
                "tool_path_invalid",
                "The project-relative path is required.",
            ))
        }
    } else {
        Ok(Some(normalized))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderToolSchema {
    pub kind: &'static str,
    pub function: ProviderFunctionSchema,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderFunctionSchema {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: Value,
}

pub fn tool_schemas() -> &'static [ProviderToolSchema; 4] {
    static SCHEMAS: OnceLock<[ProviderToolSchema; 4]> = OnceLock::new();
    SCHEMAS.get_or_init(|| {
        [
            schema(
                "list_project_files",
                "List bounded safe metadata for project-relative files.",
                json!({
                    "type": "object",
                    "properties": {
                        "prefix": {"type": "string", "maxLength": MAX_PATH_BYTES},
                        "depth": {"type": "integer", "minimum": 1, "maximum": MAX_LIST_DEPTH}
                    },
                    "additionalProperties": false
                }),
            ),
            schema(
                "read_project_text",
                "Read one approved UTF-8 project file.",
                json!({
                    "type": "object",
                    "properties": {"path": {"type": "string", "minLength": 1, "maxLength": MAX_PATH_BYTES}},
                    "required": ["path"],
                    "additionalProperties": false
                }),
            ),
            schema(
                "write_project_text",
                "Write one approved UTF-8 project file with a concurrency guard.",
                json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "minLength": 1, "maxLength": MAX_PATH_BYTES},
                        "content": {"type": "string", "maxLength": MAX_WRITE_TEXT_BYTES},
                        "expectedSha256": {"type": "string", "pattern": "^[A-Fa-f0-9]{64}$"},
                        "createOnly": {"const": true}
                    },
                    "required": ["path", "content"],
                    "oneOf": [
                        {"required": ["expectedSha256"], "not": {"required": ["createOnly"]}},
                        {"required": ["createOnly"], "not": {"required": ["expectedSha256"]}}
                    ],
                    "additionalProperties": false
                }),
            ),
            schema(
                "run_project_check",
                "Run one approved backend-owned validation profile.",
                json!({
                    "type": "object",
                    "properties": {"checkId": {"type": "string", "enum": ["git_status", "cargo_test_workspace", "python_unittest"]}},
                    "required": ["checkId"],
                    "additionalProperties": false
                }),
            ),
        ]
    })
}

fn schema(name: &'static str, description: &'static str, parameters: Value) -> ProviderToolSchema {
    ProviderToolSchema {
        kind: "function",
        function: ProviderFunctionSchema {
            name,
            description,
            parameters,
        },
    }
}
