//! Read-only projection of the repository's canonical skill catalog.
//!
//! The registry is the allow-list for discovery; the skill frontmatter is the
//! source of display metadata.  This module deliberately does not copy skill
//! bodies into the application response.

use crate::state::AppError;
use serde::Serialize;
use serde_yaml::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 256;
const MAX_SELECTED_SKILLS: usize = 8;
const MAX_SELECTED_CONTEXT_BYTES: usize = 128 * 1024;
const MAX_RUNTIME_PROMPT_BYTES: usize = 256 * 1024;
const INTERNAL_IDS: &[&str] = &["codexkit-repository-maintenance"];
const ALLOWED_RISK: &[&str] = &["read-only", "low", "medium", "high"];
const ALLOWED_MATURITY: &[&str] = &["draft", "experimental", "beta", "stable", "release"];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillLocaleText {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillCatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub risk: String,
    pub maturity: String,
    pub locale_text: BTreeMap<String, SkillLocaleText>,
}

#[derive(Debug, Clone)]
struct RegistryEntry {
    id: String,
    path: String,
    risk: String,
    maturity: String,
}

/// Load the canonical catalog from a KIT repository root.
pub fn load_skill_catalog(root: impl AsRef<Path>) -> Result<Vec<SkillCatalogEntry>, AppError> {
    let root = validate_catalog_root(root.as_ref(), "skill_catalog_invalid")?;
    let entries = load_registry(&root, "skill_catalog_invalid")?;
    let mut projected = Vec::with_capacity(entries.len());
    for entry in entries {
        let bytes = bounded_read_at(&root, Path::new(&entry.path), "skill_catalog_invalid")?;
        projected.push(project_entry(&entry, &bytes, "skill_catalog_invalid")?);
    }
    projected.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(projected)
}

/// Expand only the explicitly selected canonical skills for a backend runtime request.
/// The renderer receives IDs and catalog metadata, never these instruction bodies.
pub fn load_selected_skill_context(
    root: impl AsRef<Path>,
    selected_ids: &[String],
) -> Result<String, AppError> {
    if selected_ids.is_empty() {
        return Ok(String::new());
    }
    if selected_ids.len() > MAX_SELECTED_SKILLS {
        return Err(selection_invalid());
    }

    let root = validate_catalog_root(root.as_ref(), "skill_selection_invalid")?;
    let registry = load_registry(&root, "skill_selection_invalid")?;
    let allowed: BTreeMap<_, _> = registry
        .into_iter()
        .map(|entry| (entry.id.clone(), entry))
        .collect();
    let mut seen = BTreeSet::new();
    let mut context = String::from(
        "Selected canonical GameStudio-CodexKIT workflows follow. Apply their safety and evidence contracts.\n\n",
    );

    for id in selected_ids {
        if !valid_id(id) || !seen.insert(id.as_str()) {
            return Err(selection_invalid());
        }
        let entry = allowed.get(id).ok_or_else(selection_invalid)?;
        let bytes = bounded_read_at(&root, Path::new(&entry.path), "skill_selection_invalid")?;
        project_entry(entry, &bytes, "skill_selection_invalid")?;
        let text = std::str::from_utf8(&bytes).map_err(|_| selection_invalid())?;
        let section = format!("## Skill: {id}\n\n{text}\n\n");
        let next_len = context
            .len()
            .checked_add(section.len())
            .ok_or_else(selection_invalid)?;
        if next_len > MAX_SELECTED_CONTEXT_BYTES {
            return Err(selection_invalid());
        }
        context.push_str(&section);
    }
    Ok(context)
}

/// Compose the runtime-only prompt while keeping the persisted user message untouched.
pub fn compose_runtime_prompt(
    user_prompt: &str,
    selected_context: &str,
) -> Result<String, AppError> {
    let prompt = if selected_context.is_empty() {
        user_prompt.to_owned()
    } else {
        format!("{selected_context}\n---\nUser request (preserve exactly):\n{user_prompt}")
    };
    if prompt.len() > MAX_RUNTIME_PROMPT_BYTES {
        return Err(selection_invalid());
    }
    Ok(prompt)
}

fn load_registry(root: &Path, error_code: &'static str) -> Result<Vec<RegistryEntry>, AppError> {
    let registry = bounded_read_at(root, Path::new("registry/capabilities.yaml"), error_code)?;
    let document: Value = serde_yaml::from_slice(&registry)
        .map_err(|_| invalid(error_code, "Registry metadata is malformed."))?;
    let capabilities = document
        .get("capabilities")
        .and_then(Value::as_sequence)
        .ok_or_else(|| invalid(error_code, "Registry capabilities are malformed."))?;
    if capabilities.len() > MAX_ENTRIES {
        return Err(invalid(error_code, "Skill catalog exceeds safety limits."));
    }

    let mut entries = Vec::with_capacity(capabilities.len());
    let mut ids = BTreeSet::new();
    for item in capabilities {
        let Some(mapping) = item.as_mapping() else {
            return Err(invalid(
                error_code,
                "Registry capability entry is malformed.",
            ));
        };
        let id = scalar(mapping, "id", error_code)?;
        let path = scalar(mapping, "path", error_code)?;
        let risk = scalar(mapping, "risk_level", error_code)?;
        let maturity = scalar(mapping, "maturity", error_code)?;
        if !ids.insert(id.clone()) {
            return Err(invalid(
                error_code,
                "Registry capability IDs are duplicated.",
            ));
        }

        // Internal and non-root paths never become project-facing entries.
        if INTERNAL_IDS.contains(&id.as_str()) || !path.starts_with("skills/") {
            continue;
        }
        if !ALLOWED_RISK.contains(&risk.as_str()) || !ALLOWED_MATURITY.contains(&maturity.as_str())
        {
            return Err(invalid(
                error_code,
                "Registry capability has an unsupported risk or maturity.",
            ));
        }
        let expected = format!("skills/{id}/SKILL.md");
        if path != expected || !valid_id(&id) {
            return Err(invalid(
                error_code,
                "Registry capability path or id is invalid.",
            ));
        }
        entries.push(RegistryEntry {
            id,
            path,
            risk,
            maturity,
        });
    }

    Ok(entries)
}

fn project_entry(
    registry_entry: &RegistryEntry,
    bytes: &[u8],
    error_code: &'static str,
) -> Result<SkillCatalogEntry, AppError> {
    let frontmatter = parse_frontmatter(bytes, error_code)?;
    let name = required_string(&frontmatter, "name", error_code)?;
    let description = required_string(&frontmatter, "description", error_code)?;
    if name != registry_entry.id || !description.starts_with("Use when") {
        return Err(invalid(error_code, "Skill frontmatter is malformed."));
    }
    let studio = frontmatter
        .get("metadata")
        .and_then(Value::as_mapping)
        .and_then(|metadata| metadata.get(Value::String("studio".into())))
        .and_then(Value::as_mapping)
        .ok_or_else(|| invalid(error_code, "Skill frontmatter metadata is malformed."))?;
    let risk = required_mapping_string(studio, "risk_level", error_code)?;
    let maturity = required_mapping_string(studio, "maturity", error_code)?;
    if risk != registry_entry.risk || maturity != registry_entry.maturity {
        return Err(invalid(
            error_code,
            "Skill frontmatter disagrees with registry metadata.",
        ));
    }
    let english_locale = SkillLocaleText {
        name: name.clone(),
        description: description.clone(),
    };
    let (vi_name, vi_description) =
        crate::skill_locale_vi::project(&registry_entry.id, &description);
    let mut locale_text = BTreeMap::new();
    locale_text.insert("en-US".into(), english_locale);
    locale_text.insert(
        "vi-VN".into(),
        SkillLocaleText {
            name: vi_name,
            description: vi_description,
        },
    );
    Ok(SkillCatalogEntry {
        id: registry_entry.id.clone(),
        name,
        description,
        risk,
        maturity,
        locale_text,
    })
}

fn validate_catalog_root(root: &Path, error_code: &'static str) -> Result<PathBuf, AppError> {
    let metadata = std::fs::symlink_metadata(root)
        .map_err(|_| invalid(error_code, "Canonical skill catalog cannot be read."))?;
    if !metadata.is_dir() || is_link_or_reparse(&metadata) {
        return Err(invalid(
            error_code,
            "Canonical skill catalog cannot be read safely.",
        ));
    }
    Ok(root.to_path_buf())
}

fn bounded_read_at(
    root: &Path,
    relative: &Path,
    error_code: &'static str,
) -> Result<Vec<u8>, AppError> {
    let path = safe_catalog_path(root, relative, error_code)?;
    let file = File::open(path)
        .map_err(|_| invalid(error_code, "Canonical skill catalog cannot be read."))?;
    let mut bytes = Vec::new();
    file.take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid(error_code, "Canonical skill catalog cannot be read."))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(invalid(
            error_code,
            "Canonical skill catalog contains an oversized file.",
        ));
    }
    Ok(bytes)
}

fn safe_catalog_path(
    root: &Path,
    relative: &Path,
    error_code: &'static str,
) -> Result<PathBuf, AppError> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(segment) = component else {
            return Err(invalid(
                error_code,
                "Canonical skill catalog path is invalid.",
            ));
        };
        current.push(segment);
        let metadata = std::fs::symlink_metadata(&current)
            .map_err(|_| invalid(error_code, "Canonical skill catalog cannot be read."))?;
        if is_link_or_reparse(&metadata) {
            return Err(invalid(
                error_code,
                "Canonical skill catalog cannot be read safely.",
            ));
        }
    }
    Ok(current)
}

fn is_link_or_reparse(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    false
}

fn parse_frontmatter(bytes: &[u8], error_code: &'static str) -> Result<Value, AppError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| invalid(error_code, "Skill frontmatter is malformed."))?;
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Err(invalid(error_code, "Skill frontmatter is missing."));
    }
    let body = lines
        .take_while(|line| line.trim() != "---")
        .collect::<Vec<_>>()
        .join("\n");
    if !text.lines().skip(1).any(|line| line.trim() == "---") {
        return Err(invalid(error_code, "Skill frontmatter is unterminated."));
    }
    serde_yaml::from_str(&body).map_err(|_| invalid(error_code, "Skill frontmatter is malformed."))
}

fn scalar(
    mapping: &serde_yaml::Mapping,
    key: &str,
    error_code: &'static str,
) -> Result<String, AppError> {
    mapping
        .get(Value::String(key.into()))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid(error_code, "Registry capability entry is malformed."))
}

fn required_string(
    mapping: &Value,
    key: &str,
    error_code: &'static str,
) -> Result<String, AppError> {
    mapping
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid(error_code, "Skill frontmatter is malformed."))
}

fn required_mapping_string(
    mapping: &serde_yaml::Mapping,
    key: &str,
    error_code: &'static str,
) -> Result<String, AppError> {
    mapping
        .get(Value::String(key.into()))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid(error_code, "Skill frontmatter metadata is malformed."))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn invalid(code: &'static str, message: &str) -> AppError {
    AppError::new(code, message)
}

fn selection_invalid() -> AppError {
    AppError::new(
        "skill_selection_invalid",
        "Selected skills are unavailable or outside safety limits.",
    )
}
