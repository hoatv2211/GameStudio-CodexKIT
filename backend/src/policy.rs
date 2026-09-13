use crate::state::AppError;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalProjectRoot(PathBuf);

impl CanonicalProjectRoot {
    pub fn as_path(&self) -> &Path {
        &self.0
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn to_path_buf(&self) -> PathBuf {
        self.0.clone()
    }
}
impl AsRef<Path> for CanonicalProjectRoot {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

pub struct WorkspacePolicy;

impl WorkspacePolicy {
    pub fn validate_root(path: &Path) -> Result<CanonicalProjectRoot, AppError> {
        let raw = path.to_str().ok_or_else(|| {
            AppError::new(
                "workspace_root_invalid",
                "Workspace root must be valid UTF-8.",
            )
        })?;
        if !path.is_absolute() || raw.chars().any(char::is_control) {
            return Err(AppError::new(
                "workspace_root_invalid",
                "Workspace root must be an absolute local path.",
            ));
        }
        if is_network(path) {
            return Err(AppError::new(
                "workspace_network_path",
                "Network workspace roots are not supported.",
            ));
        }
        if has_reparse_ancestor(path)? {
            return Err(AppError::new(
                "workspace_reparse_point",
                "Reparse-point workspace paths are not supported.",
            ));
        }
        let metadata = std::fs::symlink_metadata(path).map_err(|_| {
            AppError::new(
                "workspace_root_unreadable",
                "Workspace root could not be read.",
            )
        })?;
        if is_reparse(&metadata) || !metadata.is_dir() {
            return Err(AppError::new(
                "workspace_root_invalid",
                "Workspace root must be a regular directory.",
            ));
        }
        let canonical = std::fs::canonicalize(path).map_err(|_| {
            AppError::new(
                "workspace_root_unreadable",
                "Workspace root could not be resolved.",
            )
        })?;
        if is_network(&canonical) {
            return Err(AppError::new(
                "workspace_reparse_point",
                "Reparse-point workspace paths are not supported.",
            ));
        }
        Ok(CanonicalProjectRoot(canonical))
    }
    pub fn revalidate_root(root: &CanonicalProjectRoot) -> Result<(), AppError> {
        let checked = Self::validate_root(root.as_path())?;
        if checked.0 != root.0 {
            return Err(AppError::new(
                "workspace_root_changed",
                "Workspace root changed during the operation.",
            ));
        }
        Ok(())
    }
}

/// Reject project paths which may contain credentials or build/VCS internals.
pub fn is_denied_project_path(relative: &Path) -> bool {
    relative.components().any(|component| match component {
        std::path::Component::Normal(name) => {
            let lower = name.to_string_lossy().to_ascii_lowercase();
            matches!(
                lower.as_str(),
                ".git"
                    | "node_modules"
                    | "target"
                    | "library"
                    | "temp"
                    | "logs"
                    | "obj"
                    | "build"
                    | "builds"
                    | "dist"
                    | ".vs"
                    | ".env"
                    | "secrets.json"
            ) || lower.starts_with(".env.")
                || lower.ends_with(".pem")
                || lower.ends_with(".key")
                || lower.ends_with(".p12")
                || lower.ends_with(".pfx")
                || lower.starts_with("credentials")
        }
        _ => true,
    })
}

pub fn resolve_existing_regular_file(
    root: &CanonicalProjectRoot,
    relative: &Path,
) -> Result<PathBuf, AppError> {
    WorkspacePolicy::revalidate_root(root)?;
    validate_tool_relative_path(relative)?;
    if is_denied_project_path(relative) {
        return Err(AppError::new(
            "workspace_path_denied",
            "Workspace path is not available for this operation.",
        ));
    }
    let candidate = root.as_path().join(relative);
    let metadata = std::fs::symlink_metadata(&candidate).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::new("workspace_path_missing", "Workspace file is missing.")
        } else {
            AppError::new(
                "workspace_path_unreadable",
                "Workspace file could not be inspected.",
            )
        }
    })?;
    if is_reparse(&metadata) {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    if !metadata.is_file() {
        return Err(AppError::new(
            "workspace_path_invalid",
            "Workspace path must name a regular file.",
        ));
    }
    let canonical = std::fs::canonicalize(&candidate).map_err(|_| {
        AppError::new(
            "workspace_path_unreadable",
            "Workspace file could not be resolved.",
        )
    })?;
    if !canonical.starts_with(root.as_path())
        || has_reparse_ancestor_between(root.as_path(), &candidate)?
    {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    Ok(canonical)
}

pub fn resolve_missing_regular_file(
    root: &CanonicalProjectRoot,
    relative: &Path,
) -> Result<PathBuf, AppError> {
    WorkspacePolicy::revalidate_root(root)?;
    validate_tool_relative_path(relative)?;
    if is_denied_project_path(relative) {
        return Err(AppError::new(
            "workspace_path_denied",
            "Workspace path is not available for this operation.",
        ));
    }
    let candidate = root.as_path().join(relative);
    match std::fs::symlink_metadata(&candidate) {
        Ok(_) => {
            return Err(AppError::new(
                "workspace_target_exists",
                "Workspace target already exists.",
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(AppError::new(
                "workspace_path_unreadable",
                "Workspace target could not be inspected.",
            ))
        }
    }
    let parent = candidate.parent().ok_or_else(|| {
        AppError::new(
            "workspace_parent_missing",
            "Workspace target parent is missing.",
        )
    })?;
    let parent_metadata = std::fs::symlink_metadata(parent).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::new(
                "workspace_parent_missing",
                "Workspace target parent is missing.",
            )
        } else {
            AppError::new(
                "workspace_path_unreadable",
                "Workspace target parent is unavailable.",
            )
        }
    })?;
    if is_reparse(&parent_metadata) || !parent_metadata.is_dir() {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace target parent is outside the project root.",
        ));
    }
    let canonical_parent = std::fs::canonicalize(parent).map_err(|_| {
        AppError::new(
            "workspace_path_unreadable",
            "Workspace target parent could not be resolved.",
        )
    })?;
    if !canonical_parent.starts_with(root.as_path())
        || has_reparse_ancestor_between(root.as_path(), parent)?
    {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace target parent is outside the project root.",
        ));
    }
    Ok(candidate)
}

fn validate_tool_relative_path(relative: &Path) -> Result<(), AppError> {
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
        || relative
            .to_str()
            .ok_or_else(|| {
                AppError::new(
                    "workspace_path_escape",
                    "Workspace path is not valid UTF-8.",
                )
            })?
            .chars()
            .any(char::is_control)
    {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    Ok(())
}

/// Final pathname validation for the file replacement primitive. This is kept
/// adjacent to the final IO call so tests can reject a swap at that boundary.
pub fn revalidate_final_file_target(
    root: &Path,
    relative: &Path,
    expected_sha256: Option<&str>,
    create_only: bool,
) -> Result<PathBuf, AppError> {
    let root = WorkspacePolicy::validate_root(root)?;
    if create_only {
        return resolve_missing_regular_file(&root, relative);
    }
    let target = resolve_existing_regular_file(&root, relative)?;
    let actual = sha256_path(&target)?;
    if expected_sha256.is_some_and(|expected| expected != actual) {
        return Err(AppError::new(
            "tool_hash_drift",
            "Workspace file changed before replacement.",
        ));
    }
    Ok(target)
}

fn sha256_path(path: &Path) -> Result<String, AppError> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|_| AppError::new("workspace_read_failed", "Workspace file could not be read."))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| {
            AppError::new("workspace_read_failed", "Workspace file could not be read.")
        })?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn resolve_inside(
    root: &CanonicalProjectRoot,
    relative: &Path,
) -> Result<(PathBuf, String), AppError> {
    if relative.is_absolute()
        || relative.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
        || relative
            .to_str()
            .ok_or_else(|| {
                AppError::new(
                    "workspace_path_escape",
                    "Workspace path is not valid UTF-8.",
                )
            })?
            .chars()
            .any(char::is_control)
    {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    let candidate = root.0.join(relative);
    let canonical = std::fs::canonicalize(&candidate).map_err(|_| {
        AppError::new(
            "workspace_path_missing",
            "Workspace path could not be resolved.",
        )
    })?;
    if !canonical.starts_with(&root.0) || has_reparse_ancestor_between(&root.0, &candidate)? {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    let rel = canonical
        .strip_prefix(&root.0)
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .replace('\\', "/");
    Ok((canonical, rel))
}

fn is_network(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("//")
        || s.starts_with("\\\\?\\UNC\\")
        || (s.starts_with("\\\\") && !s.starts_with("\\\\?\\"))
}
fn has_reparse_ancestor(path: &Path) -> Result<bool, AppError> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        let m = std::fs::symlink_metadata(p).map_err(|_| {
            AppError::new(
                "workspace_root_unreadable",
                "Workspace path metadata could not be read.",
            )
        })?;
        if is_reparse(&m) {
            return Ok(true);
        }
        cur = p.parent();
    }
    Ok(false)
}
fn has_reparse_ancestor_between(root: &Path, path: &Path) -> Result<bool, AppError> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        let m = std::fs::symlink_metadata(p).map_err(|_| {
            AppError::new(
                "workspace_path_unreadable",
                "Workspace path metadata could not be read.",
            )
        })?;
        if is_reparse(&m) {
            return Ok(true);
        }
        if p == root {
            break;
        }
        cur = p.parent();
    }
    Ok(false)
}
pub(crate) fn has_reparse_ancestor_between_public(
    root: &Path,
    path: &Path,
) -> Result<bool, AppError> {
    has_reparse_ancestor_between(root, path)
}
pub(crate) fn is_reparse(metadata: &std::fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}
