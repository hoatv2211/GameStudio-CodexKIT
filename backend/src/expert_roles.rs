//! Safe, localized projection of the canonical agent-role registry.

use crate::state::AppError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_REGISTRY_BYTES: u64 = 512 * 1024;
const MAX_ROLES: usize = 100;
const MAX_LIST_ITEMS: usize = 32;
const MAX_ID_CHARS: usize = 100;
const MAX_PATH_CHARS: usize = 300;
const MAX_DESCRIPTION_CHARS: usize = 1_000;
const MAX_ITEM_CHARS: usize = 500;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpertRoleLocaleText {
    pub name: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discipline: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpertRole {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub sandbox_mode: String,
    pub reasoning_effort: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discipline: Option<String>,
    pub required_skills: Vec<String>,
    pub owned_scope_patterns: Vec<String>,
    pub read_scope_patterns: Vec<String>,
    pub forbidden_actions: Vec<String>,
    pub validation_commands: Vec<String>,
    pub domain_tags: Vec<String>,
    pub supported_engines: Vec<String>,
    pub availability: String,
    pub locale_text: BTreeMap<String, ExpertRoleLocaleText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleRegistry {
    schema_version: u32,
    agent_roles: Vec<RoleEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleEntry {
    id: String,
    path: String,
    description: String,
    sandbox_mode: String,
    reasoning_effort: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    discipline: Option<String>,
    #[serde(default)]
    required_skills: Vec<String>,
    #[serde(default)]
    owned_scope_patterns: Vec<String>,
    #[serde(default)]
    read_scope_patterns: Vec<String>,
    #[serde(default)]
    forbidden_actions: Vec<String>,
    #[serde(default)]
    validation_commands: Vec<String>,
    #[serde(default)]
    concurrency_group: Option<String>,
}

fn invalid() -> AppError {
    AppError::new(
        "role_catalog_invalid",
        "Expert role catalog is invalid and was left unchanged.",
    )
}

fn absolute_catalog_root(root: &Path) -> Result<PathBuf, AppError> {
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir().map_err(|_| invalid())?.join(root)
    };
    if root
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(invalid());
    }
    Ok(root)
}

fn validate_catalog_root(root: &Path) -> Result<(), AppError> {
    let mut current = Some(root);
    while let Some(path) = current {
        let metadata = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
        if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
            return Err(invalid());
        }
        current = path.parent();
    }
    Ok(())
}

fn validate_catalog_directory(root: &Path, directory: &Path) -> Result<(), AppError> {
    validate_catalog_root(root)?;
    let relative = directory.strip_prefix(root).map_err(|_| invalid())?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return Err(invalid());
        };
        current.push(component);
        let metadata = std::fs::symlink_metadata(&current).map_err(|_| invalid())?;
        if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
            return Err(invalid());
        }
    }
    Ok(())
}

fn validate_catalog_file(root: &Path, path: &Path) -> Result<std::fs::Metadata, AppError> {
    let parent = path.parent().ok_or_else(invalid)?;
    validate_catalog_directory(root, parent)?;
    let metadata = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
    if crate::policy::is_reparse(&metadata) || !metadata.is_file() {
        return Err(invalid());
    }
    Ok(metadata)
}

fn bounded_file(root: &Path, path: &Path) -> Result<Vec<u8>, AppError> {
    let metadata = validate_catalog_file(root, path)?;
    if metadata.len() > MAX_REGISTRY_BYTES {
        return Err(invalid());
    }
    let metadata = validate_catalog_file(root, path)?;
    if metadata.len() > MAX_REGISTRY_BYTES {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| invalid())?
        .take(MAX_REGISTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_REGISTRY_BYTES {
        return Err(invalid());
    }
    validate_catalog_file(root, path)?;
    Ok(bytes)
}

fn valid_text(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= maximum
        && !value.chars().any(char::is_control)
}

fn valid_id(value: &str) -> bool {
    valid_text(value, MAX_ID_CHARS)
        && value.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
        && !value.starts_with('-')
        && !value.ends_with('-')
        && !value.contains("--")
}

fn valid_list(values: &[String]) -> bool {
    values.len() <= MAX_LIST_ITEMS && values.iter().all(|value| valid_text(value, MAX_ITEM_CHARS))
}

fn validate_role_path(root: &Path, value: &str) -> Result<bool, AppError> {
    if !valid_text(value, MAX_PATH_CHARS) {
        return Err(invalid());
    }
    let relative = Path::new(value);
    let components: Vec<_> = relative.components().collect();
    if components.len() != 2
        || !matches!(components[0], Component::Normal(component) if component == "agents")
        || !matches!(components[1], Component::Normal(_))
        || relative.extension().and_then(|value| value.to_str()) != Some("toml")
    {
        return Err(invalid());
    }

    let agents = root.join("agents");
    match std::fs::symlink_metadata(&agents) {
        Ok(metadata) if crate::policy::is_reparse(&metadata) || !metadata.is_dir() => {
            return Err(invalid())
        }
        Ok(_) => validate_catalog_directory(root, &agents)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            validate_catalog_root(root)?;
            return Ok(false);
        }
        Err(_) => return Err(invalid()),
    }
    let path = root.join(relative);
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) if crate::policy::is_reparse(&metadata) || !metadata.is_file() => {
            Err(invalid())
        }
        Ok(_) => {
            validate_catalog_file(root, &path)?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            validate_catalog_directory(root, &agents)?;
            Ok(false)
        }
        Err(_) => Err(invalid()),
    }
}

fn role_name(id: &str) -> String {
    id.split('-')
        .map(|token| match token {
            "ai" => "AI".to_owned(),
            "api" => "API".to_owned(),
            "cpp" => "C++".to_owned(),
            "csharp" => "C#".to_owned(),
            "golang" => "Go".to_owned(),
            "liveops" => "LiveOps".to_owned(),
            "lua" => "Lua".to_owned(),
            "qa" => "QA".to_owned(),
            "sre" => "SRE".to_owned(),
            "ui" => "UI".to_owned(),
            "unity" => "Unity".to_owned(),
            other => {
                let mut characters = other.chars();
                match characters.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), characters.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn domain_tags(entry: &RoleEntry) -> Vec<String> {
    let mut tags = BTreeSet::new();
    for value in entry
        .discipline
        .iter()
        .chain(std::iter::once(&entry.id))
        .chain(entry.required_skills.iter())
    {
        for token in value.split(|character: char| !character.is_ascii_alphanumeric()) {
            let token = token.to_ascii_lowercase();
            if token.len() >= 2 && !matches!(token.as_str(), "and" | "the" | "for" | "with") {
                tags.insert(token);
            }
            if tags.len() == 12 {
                break;
            }
        }
        if tags.len() == 12 {
            break;
        }
    }
    if tags.is_empty() {
        tags.insert("studio".to_owned());
    }
    tags.into_iter().collect()
}

fn supported_engines(entry: &RoleEntry) -> Vec<String> {
    let searchable = std::iter::once(entry.id.as_str())
        .chain(entry.discipline.as_deref())
        .chain(entry.owned_scope_patterns.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let mut engines = Vec::new();
    for engine in ["unity", "unreal", "godot", "web"] {
        if searchable.contains(engine) {
            engines.push(engine.to_owned());
        }
    }
    if engines.is_empty() {
        engines.push("any".to_owned());
    }
    engines
}

pub fn load_expert_roles(root: &Path) -> Result<Vec<ExpertRole>, AppError> {
    let root = absolute_catalog_root(root)?;
    validate_catalog_root(&root)?;
    let registry_path = root.join("registry/agent-roles.yaml");
    let bytes = bounded_file(&root, &registry_path)?;
    let registry: RoleRegistry = serde_yaml::from_slice(&bytes).map_err(|_| invalid())?;
    if registry.schema_version != 1 || registry.agent_roles.len() > MAX_ROLES {
        return Err(invalid());
    }

    let mut seen = BTreeSet::new();
    let mut roles = Vec::with_capacity(registry.agent_roles.len());
    for entry in registry.agent_roles {
        let _ = &entry.concurrency_group;
        if !valid_id(&entry.id)
            || !seen.insert(entry.id.clone())
            || !valid_text(&entry.description, MAX_DESCRIPTION_CHARS)
            || !matches!(entry.sandbox_mode.as_str(), "read-only" | "workspace-write")
            || !matches!(
                entry.reasoning_effort.as_str(),
                "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
            )
            || entry
                .kind
                .as_deref()
                .is_some_and(|kind| !matches!(kind, "core" | "specialist"))
            || entry
                .discipline
                .as_deref()
                .is_some_and(|value| !valid_text(value, MAX_ITEM_CHARS))
            || !valid_list(&entry.required_skills)
            || !valid_list(&entry.owned_scope_patterns)
            || !valid_list(&entry.read_scope_patterns)
            || !valid_list(&entry.forbidden_actions)
            || !valid_list(&entry.validation_commands)
        {
            return Err(invalid());
        }
        let available = validate_role_path(&root, &entry.path)?;
        let name = role_name(&entry.id);
        let (vi_name, vi_description, vi_discipline) = crate::role_locale_vi::project(
            &entry.id,
            &name,
            &entry.description,
            entry.discipline.as_deref(),
        );
        let locale_text = BTreeMap::from([
            (
                "en-US".to_owned(),
                ExpertRoleLocaleText {
                    name: name.clone(),
                    description: entry.description.clone(),
                    discipline: entry.discipline.clone(),
                },
            ),
            (
                "vi-VN".to_owned(),
                ExpertRoleLocaleText {
                    name: vi_name,
                    description: vi_description,
                    discipline: vi_discipline,
                },
            ),
        ]);
        let domain_tags = domain_tags(&entry);
        let supported_engines = supported_engines(&entry);
        roles.push(ExpertRole {
            id: entry.id,
            name,
            description: entry.description,
            kind: entry.kind.unwrap_or_else(|| "core".to_owned()),
            sandbox_mode: entry.sandbox_mode,
            reasoning_effort: entry.reasoning_effort,
            discipline: entry.discipline,
            required_skills: entry.required_skills,
            owned_scope_patterns: entry.owned_scope_patterns,
            read_scope_patterns: entry.read_scope_patterns,
            forbidden_actions: entry.forbidden_actions,
            validation_commands: entry.validation_commands,
            domain_tags,
            supported_engines,
            availability: if available {
                "available"
            } else {
                "unavailable"
            }
            .to_owned(),
            locale_text,
        });
    }
    roles.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(roles)
}
