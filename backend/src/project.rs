use crate::state::{AppError, ProjectRecord, WorkspaceStore};
use std::io::Read;
use std::path::Path;

const MAX_VERSION_MARKER_BYTES: u64 = 16 * 1024;

pub fn validate_project_path_shape(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute() {
        return Err(AppError::new(
            "project_path",
            "Project path must be absolute.",
        ));
    }
    if is_network_path(path) {
        return Err(AppError::new(
            "project_network_path",
            "Network and UNC project paths are not supported.",
        ));
    }
    Ok(())
}

pub fn validate_windows_file_attributes(attributes: u32) -> Result<(), AppError> {
    if attributes & 0x400 != 0 {
        return Err(AppError::new(
            "project_reparse_point",
            "Reparse-point project paths are not supported.",
        ));
    }
    Ok(())
}

pub fn register_project(
    store: &mut WorkspaceStore,
    path: &Path,
) -> Result<ProjectRecord, AppError> {
    validate_project_path_shape(path)?;
    validate_reparse_ancestors(path)?;
    let canonical = std::fs::canonicalize(path).map_err(|_| {
        AppError::new(
            "project_missing",
            "Project path does not exist or cannot be read.",
        )
    })?;
    if is_network_path(&canonical) {
        return Err(AppError::new(
            "project_network_path",
            "Network and UNC project paths are not supported.",
        ));
    }
    validate_reparse_ancestors(&canonical)?;
    let assets = canonical.join("Assets");
    let assets_metadata = marker_metadata(&assets, "Unity Assets marker is missing.")?;
    if !assets_metadata.is_dir() {
        return Err(AppError::new(
            "project_not_unity",
            "Unity Assets marker is missing.",
        ));
    }
    let settings = canonical.join("ProjectSettings");
    let settings_metadata = marker_metadata(&settings, "Unity ProjectSettings marker is missing.")?;
    if !settings_metadata.is_dir() {
        return Err(AppError::new(
            "project_not_unity",
            "Unity ProjectSettings marker is missing.",
        ));
    }
    let version_path = settings.join("ProjectVersion.txt");
    let metadata = marker_metadata(&version_path, "Unity ProjectVersion marker is missing.")?;
    if !metadata.is_file() {
        return Err(AppError::new(
            "project_marker_invalid",
            "Unity version marker is not a regular file.",
        ));
    }
    let mut version_handle = std::fs::File::open(&version_path).map_err(|_| {
        AppError::new(
            "project_marker_invalid",
            "Unity version marker could not be opened safely.",
        )
    })?;
    if version_handle
        .metadata()
        .map_err(|_| {
            AppError::new(
                "project_marker_invalid",
                "Unity version marker metadata could not be read.",
            )
        })?
        .len()
        > MAX_VERSION_MARKER_BYTES
    {
        return Err(AppError::new(
            "project_marker_invalid",
            "Unity version marker is unexpectedly large.",
        ));
    }
    let mut version_bytes = Vec::new();
    version_handle
        .by_ref()
        .take(MAX_VERSION_MARKER_BYTES + 1)
        .read_to_end(&mut version_bytes)
        .map_err(|_| {
            AppError::new(
                "project_marker_invalid",
                "Unity version marker could not be read.",
            )
        })?;
    if version_bytes.len() as u64 > MAX_VERSION_MARKER_BYTES {
        return Err(AppError::new(
            "project_marker_invalid",
            "Unity version marker is unexpectedly large.",
        ));
    }
    let version_file = String::from_utf8(version_bytes).map_err(|_| {
        AppError::new(
            "project_marker_invalid",
            "Unity version marker is not valid UTF-8.",
        )
    })?;
    let unity_version = version_file
        .lines()
        .find_map(|line| line.strip_prefix("m_EditorVersion:").map(str::trim))
        .filter(|version| !version.is_empty() && version.len() <= 80)
        .ok_or_else(|| AppError::new("project_marker_invalid", "Unity editor version is missing."))?
        .to_string();
    let canonical_path = canonical.to_string_lossy().into_owned();
    let name = canonical
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("Unity project")
        .to_string();
    let record = ProjectRecord {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        canonical_path: canonical_path.clone(),
        unity_version,
        registered_at: chrono::Utc::now().to_rfc3339(),
    };
    store.update(|workspace| {
        if workspace
            .projects
            .iter()
            .any(|project| paths_equal(&project.canonical_path, &canonical_path))
        {
            return Err(AppError::new(
                "project_duplicate",
                "This canonical Unity project is already registered.",
            ));
        }
        workspace.projects.insert(0, record.clone());
        Ok(record)
    })
}

fn validate_reparse_ancestors(path: &Path) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let mut current = Some(path);
        while let Some(value) = current {
            let attrs = std::fs::symlink_metadata(value).map_err(|_| {
                AppError::new(
                    "project_unreadable",
                    "Project path metadata could not be read.",
                )
            })?;
            if attrs.file_attributes() & 0x400 != 0 {
                return Err(AppError::new(
                    "project_reparse_point",
                    "Reparse-point project paths are not supported.",
                ));
            }
            current = value.parent();
        }
    }
    Ok(())
}

fn marker_metadata(path: &Path, missing_message: &str) -> Result<std::fs::Metadata, AppError> {
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| AppError::new("project_not_unity", missing_message))?;
    if metadata.file_type().is_symlink() {
        return Err(AppError::new(
            "project_reparse_point",
            "Reparse-point Unity marker paths are not supported.",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        validate_windows_file_attributes(metadata.file_attributes())?;
    }
    Ok(metadata)
}

fn paths_equal(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn is_network_path(path: &Path) -> bool {
    let display = path.to_string_lossy();
    display.starts_with("\\\\?\\UNC\\")
        || (display.starts_with("\\\\") && !display.starts_with("\\\\?\\"))
        || display.starts_with("//")
}
