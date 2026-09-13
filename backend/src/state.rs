use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

// v2 wire models are re-exported here for callers that already depend on the
// state module; the v1 Workspace and WorkspaceStore remain source-compatible.
pub use crate::model::Settings;

pub const SCHEMA_VERSION: u32 = 1;
const MAX_PROVIDERS: usize = 100;
const MAX_PROJECTS: usize = 100;
const MAX_IDEAS: usize = 1000;
const MAX_FIELD: usize = 4096;
const MAX_DESCRIPTION: usize = 20_000;
const MAX_STATE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for AppError {}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub protocol: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderInput {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub canonical_path: String,
    pub unity_version: String,
    pub registered_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct IdeaBrief {
    pub id: String,
    pub title: String,
    pub description: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaInput {
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub schema_version: u32,
    pub providers: Vec<ProviderPreset>,
    pub projects: Vec<ProjectRecord>,
    pub ideas: Vec<IdeaBrief>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            providers: vec![],
            projects: vec![],
            ideas: vec![],
        }
    }
}

#[derive(Debug)]
pub struct WorkspaceStore {
    path: PathBuf,
    workspace: Workspace,
}

impl WorkspaceStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref().to_path_buf();
        let workspace = if path.exists() {
            read_workspace(&path)?
        } else {
            Workspace::default()
        };
        Ok(Self { path, workspace })
    }

    pub fn snapshot(&self) -> Workspace {
        self.workspace.clone()
    }

    pub fn update<F, T>(&mut self, operation: F) -> Result<T, AppError>
    where
        F: FnOnce(&mut Workspace) -> Result<T, AppError>,
    {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| AppError::new("state_path", "Workspace state path is invalid."))?;
        std::fs::create_dir_all(parent).map_err(|_| {
            AppError::new(
                "state_permission",
                "Workspace state directory could not be created.",
            )
        })?;
        let lock_path = self.path.with_extension("json.lock");
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|_| {
                AppError::new("state_lock", "Workspace writer lock could not be opened.")
            })?;
        lock.try_lock_exclusive().map_err(|_| {
            AppError::new(
                "state_lock",
                "Workspace state is owned by another app instance.",
            )
        })?;
        let current = if self.path.exists() {
            read_workspace(&self.path)?
        } else {
            Workspace::default()
        };
        let mut candidate = current;
        let output = operation(&mut candidate)?;
        validate_workspace(&candidate)?;
        // Preserve v2 settings and extension fields when legacy operations update records.
        let mut document = if self.path.exists() && candidate.schema_version == 2 {
            crate::storage::Storage::new(parent).read_workspace()?
        } else {
            serde_json::json!({})
        };
        let fields = serde_json::to_value(&candidate)
            .map_err(|_| AppError::new("state_encode", "Workspace state could not be encoded."))?;
        document
            .as_object_mut()
            .ok_or_else(|| AppError::new("state_corrupt", "Invalid workspace."))?
            .extend(fields.as_object().expect("workspace object").clone());
        let encoded = serde_json::to_vec_pretty(&document)
            .map_err(|_| AppError::new("state_encode", "Workspace state could not be encoded."))?;
        let write_result = atomicwrites::AtomicFile::new(&self.path, atomicwrites::AllowOverwrite)
            .write(|file| file.write_all(&encoded))
            .map_err(|_: atomicwrites::Error<std::io::Error>| {
                AppError::new(
                    "state_write",
                    "Workspace state could not be replaced; existing data was preserved.",
                )
            });
        write_result?;
        self.workspace = candidate;
        Ok(output)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn read_workspace(path: &Path) -> Result<Workspace, AppError> {
    let mut file = std::fs::File::open(path)
        .map_err(|_| AppError::new("state_unreadable", "Workspace state could not be read."))?;
    if file
        .metadata()
        .map_err(|_| AppError::new("state_unreadable", "Workspace state could not be read."))?
        .len()
        > MAX_STATE_BYTES
    {
        return Err(AppError::new(
            "state_bounds",
            "Workspace state exceeds the file-size limit.",
        ));
    }
    let mut bytes = Vec::new();
    Read::take(&mut file, MAX_STATE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| AppError::new("state_unreadable", "Workspace state could not be read."))?;
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err(AppError::new(
            "state_bounds",
            "Workspace state exceeds the file-size limit.",
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| {
        AppError::new(
            "state_corrupt",
            "Workspace state is corrupted and was left unchanged.",
        )
    })?;
    decode_workspace_document(&value)
}

pub(crate) fn decode_workspace_document(value: &serde_json::Value) -> Result<Workspace, AppError> {
    let mut fields = value.clone();
    if value
        .get("schemaVersion")
        .and_then(serde_json::Value::as_u64)
        == Some(2)
    {
        let settings = value
            .get("settings")
            .ok_or_else(|| AppError::new("state_version", "Workspace v2 settings are missing."))?;
        let settings: Settings = serde_json::from_value(settings.clone())
            .map_err(|_| AppError::new("state_corrupt", "Invalid workspace settings."))?;
        if !settings.is_valid() {
            return Err(AppError::new(
                "state_invalid",
                "Workspace settings are invalid.",
            ));
        }
        fields
            .as_object_mut()
            .ok_or_else(|| AppError::new("state_corrupt", "Invalid workspace."))?
            .retain(|key, _| {
                matches!(
                    key.as_str(),
                    "schemaVersion" | "providers" | "projects" | "ideas"
                )
            });
    }
    let workspace: Workspace = serde_json::from_value(fields).map_err(|_| {
        AppError::new(
            "state_corrupt",
            "Workspace state is corrupted and was left unchanged.",
        )
    })?;
    validate_workspace(&workspace)?;
    Ok(workspace)
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_multiline_text(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && !value
            .chars()
            .any(|character| character.is_control() && character != '\n' && character != '\r')
}

fn validate_workspace(workspace: &Workspace) -> Result<(), AppError> {
    if !matches!(workspace.schema_version, SCHEMA_VERSION | 2) {
        return Err(AppError::new(
            "state_version",
            "Workspace state uses an unsupported schema version.",
        ));
    }
    if workspace.providers.len() > MAX_PROVIDERS
        || workspace.projects.len() > MAX_PROJECTS
        || workspace.ideas.len() > MAX_IDEAS
    {
        return Err(AppError::new(
            "state_bounds",
            "Workspace state exceeds collection limits.",
        ));
    }
    let mut ids = HashSet::new();
    let mut provider_names = HashSet::new();
    for provider in &workspace.providers {
        if !valid_text(&provider.id, 200)
            || !valid_text(&provider.name, 100)
            || !valid_text(&provider.base_url, MAX_FIELD)
            || !valid_text(&provider.model, 200)
            || !valid_text(&provider.protocol, 100)
            || !valid_text(&provider.updated_at, 100)
        {
            return Err(AppError::new(
                "state_bounds",
                "Provider state contains an invalid field.",
            ));
        }
        if !ids.insert(provider.id.as_str())
            || !provider_names.insert(provider.name.to_lowercase())
            || provider.protocol != "openai-compatible"
            || crate::network::validate_endpoint(&provider.base_url).is_err()
        {
            return Err(AppError::new(
                "state_invalid",
                "Provider state contains invalid or duplicate identity data.",
            ));
        }
    }
    let mut project_paths = HashSet::new();
    for project in &workspace.projects {
        if !valid_text(&project.id, 200)
            || !valid_text(&project.name, 200)
            || !valid_text(&project.canonical_path, MAX_FIELD)
            || !valid_text(&project.unity_version, 100)
            || !valid_text(&project.registered_at, 100)
        {
            return Err(AppError::new(
                "state_bounds",
                "Project state contains an invalid field.",
            ));
        }
        let path = Path::new(&project.canonical_path);
        let has_relative_component = path.components().any(|component| {
            matches!(
                component,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )
        });
        if !ids.insert(project.id.as_str())
            || crate::project::validate_project_path_shape(path).is_err()
            || has_relative_component
            || !project_paths.insert(normalize_project_identity(&project.canonical_path))
        {
            return Err(AppError::new(
                "state_invalid",
                "Project state contains invalid or duplicate canonical identity data.",
            ));
        }
    }
    for idea in &workspace.ideas {
        if !valid_text(&idea.id, 200)
            || !valid_text(&idea.title, 200)
            || !valid_multiline_text(&idea.description, MAX_DESCRIPTION)
            || !valid_text(&idea.created_at, 100)
        {
            return Err(AppError::new(
                "state_bounds",
                "Idea state contains an invalid field.",
            ));
        }
        if !ids.insert(idea.id.as_str()) {
            return Err(AppError::new(
                "state_invalid",
                "Workspace record IDs must be unique.",
            ));
        }
    }
    Ok(())
}

fn normalize_project_identity(value: &str) -> String {
    let slashes = value.replace('/', "\\");
    slashes
        .strip_prefix("\\\\?\\")
        .unwrap_or(&slashes)
        .trim_end_matches('\\')
        .to_lowercase()
}

pub fn save_provider_record(
    store: &mut WorkspaceStore,
    input: ProviderInput,
) -> Result<ProviderPreset, AppError> {
    let name = input.name.trim();
    let model = input.model.trim();
    if name.is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(AppError::new(
            "provider_invalid",
            "Provider name is invalid.",
        ));
    }
    if model.is_empty() || model.len() > 200 || model.chars().any(char::is_control) {
        return Err(AppError::new(
            "provider_invalid",
            "Provider model is invalid.",
        ));
    }
    if input.protocol != "openai-compatible" {
        return Err(AppError::new(
            "provider_invalid",
            "Provider protocol is not supported.",
        ));
    }
    crate::network::validate_endpoint(input.base_url.trim())
        .map_err(|message| AppError::new("endpoint_invalid", message))?;
    let provider = ProviderPreset {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.into(),
        base_url: input.base_url.trim().into(),
        model: model.into(),
        protocol: input.protocol,
        updated_at: chrono::Utc::now().to_rfc3339(),
    };
    store.update(|workspace| {
        workspace
            .providers
            .retain(|existing| !existing.name.eq_ignore_ascii_case(&provider.name));
        workspace.providers.insert(0, provider.clone());
        Ok(provider)
    })
}

pub fn add_idea_record(
    store: &mut WorkspaceStore,
    input: IdeaInput,
) -> Result<IdeaBrief, AppError> {
    let title = input.title.trim();
    let description = input.description.trim();
    if title.is_empty() || title.len() > 200 || description.is_empty() || description.len() > 20_000
    {
        return Err(AppError::new(
            "idea_invalid",
            "Idea title and description are outside allowed limits.",
        ));
    }
    let idea = IdeaBrief {
        id: uuid::Uuid::new_v4().to_string(),
        title: title.into(),
        description: description.into(),
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    store.update(|workspace| {
        workspace.ideas.insert(0, idea.clone());
        Ok(idea)
    })
}
