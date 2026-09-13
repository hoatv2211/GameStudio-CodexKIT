//! Bounded, atomic persistence for v2 workspace and task sessions.

use crate::model::{SessionIndex, Settings, TaskEvent, WORKSPACE_SCHEMA_VERSION};
use crate::schedules::{validate_index, ScheduledTaskIndex};
use crate::state::AppError;
use fs2::FileExt;
use serde_json::{Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_EVENT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;
pub const MAX_SESSION_EVENTS: usize = 10_000;
pub const MAX_TOOL_RECEIPT_BYTES: usize = 256 * 1024;
pub const MAX_TOOL_RECOVERY_TEXT_BYTES: usize = 256 * 1024;
const MAX_SESSION_DELETE_FILES: usize = 64;
const MAX_SESSION_DELETE_BYTES: usize = MAX_EVENT_BYTES * 4;
const SESSION_DELETE_ROOT: &str = "session-deletes";

pub struct Storage {
    root: PathBuf,
}

pub(crate) struct StorageOwner {
    _lock: std::fs::File,
}

#[derive(Debug)]
enum ProjectionPreimage {
    Missing,
    Readable(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq)]
enum StorageRootState {
    Missing,
    Directory,
}

fn projection_unreadable() -> AppError {
    AppError::new(
        "state_unreadable",
        "Session projection could not be read safely.",
    )
}

fn classify_storage_root_with_reparse<M, P>(
    metadata: M,
    is_reparse: P,
) -> Result<StorageRootState, AppError>
where
    M: FnOnce() -> std::io::Result<std::fs::Metadata>,
    P: FnOnce(&std::fs::Metadata) -> bool,
{
    match metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(StorageRootState::Missing),
        Err(_) => Err(projection_unreadable()),
        Ok(metadata) if is_reparse(&metadata) || !metadata.is_dir() => Err(projection_unreadable()),
        Ok(_) => Ok(StorageRootState::Directory),
    }
}

fn validate_storage_root_ancestors(root: &Path) -> Result<(), AppError> {
    let absolute_root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| projection_unreadable())?
            .join(root)
    };
    let mut current = Some(absolute_root.as_path());
    while let Some(path) = current {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) => {
                if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
                    return Err(projection_unreadable());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(projection_unreadable()),
        }
        current = path.parent();
    }
    Ok(())
}

fn ensure_storage_root(root: &Path) -> Result<(), AppError> {
    validate_storage_root_ancestors(root)?;
    let state = classify_storage_root_with_reparse(
        || std::fs::symlink_metadata(root),
        crate::policy::is_reparse,
    )?;
    if state == StorageRootState::Missing {
        std::fs::create_dir_all(root).map_err(|_| {
            AppError::new("state_permission", "State directory could not be created.")
        })?;
    }
    validate_storage_root_ancestors(root)?;
    match classify_storage_root_with_reparse(
        || std::fs::symlink_metadata(root),
        crate::policy::is_reparse,
    )? {
        StorageRootState::Directory => Ok(()),
        StorageRootState::Missing => Err(projection_unreadable()),
    }
}

fn classify_projection_preimage<M, R>(metadata: M, read: R) -> Result<ProjectionPreimage, AppError>
where
    M: FnOnce() -> std::io::Result<std::fs::Metadata>,
    R: FnOnce() -> Result<Vec<u8>, AppError>,
{
    classify_projection_preimage_with_reparse(metadata, read, crate::policy::is_reparse)
}

fn classify_projection_preimage_with_reparse<M, R, P>(
    metadata: M,
    read: R,
    is_reparse: P,
) -> Result<ProjectionPreimage, AppError>
where
    M: FnOnce() -> std::io::Result<std::fs::Metadata>,
    R: FnOnce() -> Result<Vec<u8>, AppError>,
    P: FnOnce(&std::fs::Metadata) -> bool,
{
    match metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(ProjectionPreimage::Missing)
        }
        Err(_) => Err(projection_unreadable()),
        Ok(metadata) if is_reparse(&metadata) || !metadata.is_file() => {
            Err(projection_unreadable())
        }
        Ok(_) => read().map(ProjectionPreimage::Readable).map_err(|error| {
            if error.code == "state_bounds" {
                error
            } else {
                projection_unreadable()
            }
        }),
    }
}

fn capture_projection_preimage(root: &Path, path: &Path) -> Result<ProjectionPreimage, AppError> {
    validate_projection_path(root, path)?;
    let preimage = classify_projection_preimage(
        || std::fs::symlink_metadata(path),
        || bounded_read(path, MAX_EVENT_BYTES),
    )?;
    validate_projection_path(root, path)?;
    Ok(preimage)
}

fn validate_projection_path(root: &Path, path: &Path) -> Result<(), AppError> {
    validate_storage_root_ancestors(root)?;
    let relative = path
        .strip_prefix(root)
        .map_err(|_| projection_unreadable())?;
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(projection_unreadable());
    }

    let root_metadata = std::fs::symlink_metadata(root).map_err(|_| projection_unreadable())?;
    if crate::policy::is_reparse(&root_metadata) || !root_metadata.is_dir() {
        return Err(projection_unreadable());
    }

    let parent = path.parent().ok_or_else(projection_unreadable)?;
    let parent_relative = parent
        .strip_prefix(root)
        .map_err(|_| projection_unreadable())?;
    let mut current = root.to_path_buf();
    let mut parent_exists = true;
    for component in parent_relative.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(projection_unreadable());
        };
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
                    return Err(projection_unreadable());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                parent_exists = false;
                break;
            }
            Err(_) => return Err(projection_unreadable()),
        }
    }
    if parent_exists
        && crate::policy::has_reparse_ancestor_between_public(root, parent)
            .map_err(|_| projection_unreadable())?
    {
        return Err(projection_unreadable());
    }

    match std::fs::symlink_metadata(path) {
        Ok(metadata) if crate::policy::is_reparse(&metadata) || !metadata.is_file() => {
            Err(projection_unreadable())
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(projection_unreadable()),
    }
}

fn validate_projection_directory(root: &Path, directory: &Path) -> Result<bool, AppError> {
    validate_storage_root_ancestors(root)?;
    let relative = directory
        .strip_prefix(root)
        .map_err(|_| projection_unreadable())?;
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(projection_unreadable());
    }

    let root_metadata = std::fs::symlink_metadata(root).map_err(|_| projection_unreadable())?;
    if crate::policy::is_reparse(&root_metadata) || !root_metadata.is_dir() {
        return Err(projection_unreadable());
    }

    let mut current = root.to_path_buf();
    for component in relative.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(projection_unreadable());
        };
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
                    return Err(projection_unreadable());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(_) => return Err(projection_unreadable()),
        }
    }
    if crate::policy::has_reparse_ancestor_between_public(root, directory)
        .map_err(|_| projection_unreadable())?
    {
        return Err(projection_unreadable());
    }
    Ok(true)
}

fn ensure_projection_parent(root: &Path, path: &Path) -> Result<(), AppError> {
    validate_projection_path(root, path)?;
    let parent = path.parent().ok_or_else(projection_unreadable)?;
    std::fs::create_dir_all(parent).map_err(|_| {
        AppError::new(
            "state_permission",
            "Session directory could not be created.",
        )
    })?;
    validate_projection_path(root, path)
}

fn read_projection(root: &Path, path: &Path, max: usize) -> Result<Vec<u8>, AppError> {
    validate_projection_path(root, path)?;
    let bytes = bounded_read(path, max)?;
    validate_projection_path(root, path)?;
    Ok(bytes)
}

fn write_projection_locked(root: &Path, path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    validate_projection_path(root, path)?;
    ensure_projection_parent(root, path)?;
    validate_projection_path(root, path)?;
    atomic_write_locked(path, bytes)
}

fn restore_projection_preimage(
    root: &Path,
    path: &Path,
    preimage: &ProjectionPreimage,
) -> Result<(), AppError> {
    validate_projection_path(root, path)?;
    match preimage {
        ProjectionPreimage::Readable(previous) => atomic_write_locked(path, previous),
        ProjectionPreimage::Missing => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(AppError::new(
                "state_write",
                "Session projection could not be removed.",
            )),
        },
    }
}

struct SessionDeleteLayout {
    file_paths: Vec<PathBuf>,
    directories: Vec<PathBuf>,
}

fn collect_session_delete_layout(
    root: &Path,
    session_dir: &Path,
) -> Result<SessionDeleteLayout, AppError> {
    if !validate_projection_directory(root, session_dir)? {
        return Err(projection_unreadable());
    }

    let mut recovery_dir = None;
    for entry in std::fs::read_dir(session_dir).map_err(|_| projection_unreadable())? {
        let entry = entry.map_err(|_| projection_unreadable())?;
        let path = entry.path();
        let metadata = std::fs::symlink_metadata(&path).map_err(|_| projection_unreadable())?;
        if crate::policy::is_reparse(&metadata) {
            return Err(projection_unreadable());
        }
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(projection_unreadable)?;
        match name {
            "snapshot.json" | "results.json" | "events.jsonl" | "tool-receipts.jsonl"
                if metadata.is_file() => {}
            "tool-recovery" if metadata.is_dir() => recovery_dir = Some(path),
            _ => return Err(projection_unreadable()),
        }
    }

    let mut file_paths = vec![
        session_dir.join("snapshot.json"),
        session_dir.join("results.json"),
        session_dir.join("events.jsonl"),
        session_dir.join("tool-receipts.jsonl"),
    ];
    let mut directories = Vec::new();
    if let Some(directory) = recovery_dir {
        if !validate_projection_directory(root, &directory)? {
            return Err(projection_unreadable());
        }
        let mut recovery_paths = Vec::new();
        for entry in std::fs::read_dir(&directory).map_err(|_| projection_unreadable())? {
            let entry = entry.map_err(|_| projection_unreadable())?;
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path).map_err(|_| projection_unreadable())?;
            if crate::policy::is_reparse(&metadata) || !metadata.is_file() {
                return Err(projection_unreadable());
            }
            let name = entry.file_name();
            let name = name.to_str().ok_or_else(projection_unreadable)?;
            let recovery_id = name
                .strip_suffix(".manifest.json")
                .or_else(|| name.strip_suffix(".previous.txt"))
                .filter(|id| valid_component(id))
                .ok_or_else(projection_unreadable)?;
            if recovery_id.is_empty() {
                return Err(projection_unreadable());
            }
            recovery_paths.push(path);
        }
        recovery_paths.sort();
        file_paths.extend(recovery_paths);
        directories.push(directory);
    }
    directories.push(session_dir.to_path_buf());
    if file_paths.len().saturating_add(1) > MAX_SESSION_DELETE_FILES {
        return Err(AppError::new(
            "state_bounds",
            "Session delete exceeds the file-count limit.",
        ));
    }
    if !validate_projection_directory(root, session_dir)? {
        return Err(projection_unreadable());
    }
    Ok(SessionDeleteLayout {
        file_paths,
        directories,
    })
}

fn rebase_session_delete_path(
    path: &Path,
    session_dir: &Path,
    quarantine_dir: &Path,
) -> Result<PathBuf, AppError> {
    let relative = path
        .strip_prefix(session_dir)
        .map_err(|_| projection_unreadable())?;
    if relative
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(projection_unreadable());
    }
    Ok(quarantine_dir.join(relative))
}

fn rename_projection_directory(root: &Path, from: &Path, to: &Path) -> Result<(), AppError> {
    if !validate_projection_directory(root, from)? || validate_projection_directory(root, to)? {
        return Err(projection_unreadable());
    }
    let parent = to.parent().ok_or_else(projection_unreadable)?;
    if parent != root && !validate_projection_directory(root, parent)? {
        return Err(projection_unreadable());
    }
    std::fs::rename(from, to).map_err(|_| {
        AppError::new(
            "state_write",
            "Session directory could not be moved safely.",
        )
    })
}

fn persist_projections_with_writer<W, R>(
    paths: &[PathBuf],
    bytes: &[&[u8]],
    before: &[ProjectionPreimage],
    mut write: W,
    mut restore: R,
) -> Result<(), AppError>
where
    W: FnMut(&Path, &[u8]) -> Result<(), AppError>,
    R: FnMut(&Path, &ProjectionPreimage) -> Result<(), AppError>,
{
    let mut attempted = 0usize;
    let result = (|| {
        for (path, payload) in paths.iter().zip(bytes.iter()) {
            attempted += 1;
            write(path, payload)?;
        }
        Ok::<(), AppError>(())
    })();
    if let Err(error) = result {
        let mut rollback_failed = false;
        for index in (0..attempted).rev() {
            if restore(&paths[index], &before[index]).is_err() {
                rollback_failed = true;
            }
        }
        if rollback_failed {
            return Err(AppError::new(
                "state_rollback_failed",
                "Session projections could not be restored safely.",
            ));
        }
        return Err(error);
    }
    Ok(())
}

struct SessionDeleteTransaction<'a> {
    index_path: &'a Path,
    index_bytes: &'a [u8],
    session_dir: &'a Path,
    quarantine_dir: &'a Path,
    file_paths: &'a [PathBuf],
    directories: &'a [PathBuf],
    before: &'a [ProjectionPreimage],
}

fn delete_session_projections_with_writer<W, N, F, D, R>(
    transaction: SessionDeleteTransaction<'_>,
    mut write_index: W,
    mut rename_directory: N,
    mut remove_file: F,
    mut remove_directory: D,
    mut restore: R,
) -> Result<(), AppError>
where
    W: FnMut(&Path, &[u8]) -> Result<(), AppError>,
    N: FnMut(&Path, &Path) -> Result<(), AppError>,
    F: FnMut(&Path) -> Result<(), AppError>,
    D: FnMut(&Path) -> Result<(), AppError>,
    R: FnMut(&Path, &ProjectionPreimage) -> Result<(), AppError>,
{
    if transaction.before.len() != transaction.file_paths.len().saturating_add(1) {
        return Err(AppError::new(
            "state_bounds",
            "Session delete transaction is invalid.",
        ));
    }
    let mut renamed = false;
    let result = (|| {
        write_index(transaction.index_path, transaction.index_bytes)?;
        rename_directory(transaction.session_dir, transaction.quarantine_dir)?;
        renamed = true;
        for (path, preimage) in transaction
            .file_paths
            .iter()
            .zip(transaction.before.iter().skip(1))
        {
            if matches!(preimage, ProjectionPreimage::Readable(_)) {
                remove_file(&rebase_session_delete_path(
                    path,
                    transaction.session_dir,
                    transaction.quarantine_dir,
                )?)?;
            }
        }
        for directory in transaction.directories {
            remove_directory(&rebase_session_delete_path(
                directory,
                transaction.session_dir,
                transaction.quarantine_dir,
            )?)?;
        }
        Ok::<(), AppError>(())
    })();
    if let Err(error) = result {
        let mut rollback_failed = false;
        if renamed {
            for (path, preimage) in transaction
                .file_paths
                .iter()
                .zip(transaction.before.iter().skip(1))
                .rev()
            {
                let restored_path = rebase_session_delete_path(
                    path,
                    transaction.session_dir,
                    transaction.quarantine_dir,
                );
                if restored_path
                    .and_then(|restored_path| restore(&restored_path, preimage))
                    .is_err()
                {
                    rollback_failed = true;
                }
            }
            if !rollback_failed
                && rename_directory(transaction.quarantine_dir, transaction.session_dir).is_err()
            {
                rollback_failed = true;
            }
        }
        if !rollback_failed && restore(transaction.index_path, &transaction.before[0]).is_err() {
            rollback_failed = true;
        }
        if rollback_failed {
            return Err(AppError::new(
                "state_rollback_failed",
                "Session projections could not be restored safely.",
            ));
        }
        return Err(error);
    }
    Ok(())
}

impl Storage {
    pub(crate) fn read_milestone_plan(
        &self,
        project_id: &str,
    ) -> Result<crate::milestones::MilestonePlan, AppError> {
        if !valid_component(project_id) {
            return Err(AppError::new(
                "milestone_invalid",
                "Invalid project identity.",
            ));
        }
        let path = self
            .root
            .join("milestones")
            .join(format!("{project_id}.json"));
        let bytes = match read_projection(&self.root, &path, 8 * 1024 * 1024) {
            Ok(bytes) => bytes,
            Err(error) if error.code == "state_missing" => {
                return Ok(crate::milestones::empty(project_id))
            }
            Err(error) => return Err(error),
        };
        let plan: crate::milestones::MilestonePlan =
            serde_json::from_slice(&bytes).map_err(|_| {
                AppError::new(
                    "state_corrupt",
                    "Milestone plan is corrupt; original preserved.",
                )
            })?;
        crate::milestones::validate(&plan)?;
        if plan.project_id != project_id {
            return Err(AppError::new(
                "state_corrupt",
                "Milestone project mismatch.",
            ));
        }
        Ok(plan)
    }

    pub(crate) fn save_milestone_plan(
        &self,
        request: crate::milestones::SavePlanRequest,
    ) -> Result<crate::milestones::MilestonePlan, AppError> {
        let _lock = self.acquire_lock()?;
        let current = self.read_milestone_plan(&request.project_id)?;
        if current.revision != request.expected_revision {
            return Err(AppError::new(
                "milestone_conflict",
                "Plan changed. Reload before editing.",
            ));
        }
        let plan = crate::milestones::MilestonePlan {
            schema_version: 1,
            project_id: request.project_id,
            revision: current.revision + 1,
            milestones: request.milestones,
        };
        crate::milestones::validate(&plan)?;
        let bytes = serde_json::to_vec_pretty(&plan)
            .map_err(|_| AppError::new("state_encode", "Plan encoding failed."))?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(AppError::new("state_bounds", "Plan exceeds file limit."));
        }
        let path = self
            .root
            .join("milestones")
            .join(format!("{}.json", plan.project_id));
        write_projection_locked(&self.root, &path, &bytes)?;
        Ok(plan)
    }

    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn acquire_owner(&self) -> Result<StorageOwner, AppError> {
        ensure_storage_root(&self.root)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("backend.owner.lock"))
            .map_err(|_| AppError::new("state_lock", "Backend owner lock could not be opened."))?;
        lock.try_lock_exclusive()
            .map_err(|_| AppError::new("state_lock", "State is owned by another app instance."))?;
        Ok(StorageOwner { _lock: lock })
    }

    pub fn read_session_snapshot(
        &self,
        id: &str,
    ) -> Result<crate::model::SessionSnapshot, AppError> {
        let snapshot: crate::model::SessionSnapshot =
            self.read_session_data(id, "snapshot.json")?;
        if snapshot.id != id
            || snapshot.schema_version != 2
            || !valid_component(&snapshot.project_id)
            || snapshot.title.trim().is_empty()
            || snapshot.title.len() > 200
            || snapshot.title.chars().any(char::is_control)
            || !matches!(snapshot.runtime.as_str(), "codex-cli" | "openai-compatible")
            || !matches!(snapshot.locale.as_str(), "en-US" | "vi-VN")
            || snapshot.created_at.is_empty()
            || snapshot.updated_at.is_empty()
            || snapshot.messages.len() > 100
            || snapshot.messages.iter().any(|message| {
                !matches!(message.role.as_str(), "user" | "assistant")
                    || message.content.is_empty()
                    || message.content.len() > MAX_MESSAGE_BYTES
            })
            || (snapshot.status == crate::model::TaskStatus::Idle
                && snapshot.active_task_id.is_some())
            || (snapshot.status != crate::model::TaskStatus::Idle
                && snapshot.active_task_id.is_none())
            || snapshot
                .active_task_id
                .as_deref()
                .is_some_and(|id| !valid_component(id))
            || snapshot
                .thread_id
                .as_deref()
                .is_some_and(|id| !crate::runtime::valid_thread_id(id))
            || (snapshot.runtime != "codex-cli" && snapshot.thread_id.is_some())
        {
            return Err(AppError::new(
                "state_corrupt",
                "Session snapshot is invalid.",
            ));
        }
        Ok(snapshot)
    }

    pub(crate) fn read_schedule_index(&self) -> Result<ScheduledTaskIndex, AppError> {
        let path = self.root.join("schedules/index.json");
        let bytes = match read_projection(&self.root, &path, MAX_EVENT_BYTES) {
            Ok(bytes) => bytes,
            Err(error) if error.code == "state_missing" => return Ok(ScheduledTaskIndex::default()),
            Err(error) => return Err(error),
        };
        let index: ScheduledTaskIndex = serde_json::from_slice(&bytes).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Scheduled task state is corrupted and was left unchanged.",
            )
        })?;
        validate_index(&index).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Scheduled task state is invalid and was left unchanged.",
            )
        })?;
        Ok(index)
    }

    pub(crate) fn write_schedule_index(&self, index: &ScheduledTaskIndex) -> Result<(), AppError> {
        validate_index(index)?;
        let encoded = serde_json::to_vec_pretty(index).map_err(|_| {
            AppError::new("state_encode", "Scheduled task state could not be encoded.")
        })?;
        if encoded.len() > MAX_EVENT_BYTES {
            return Err(AppError::new(
                "state_bounds",
                "Scheduled task state exceeds its size limit.",
            ));
        }
        let _lock = self.acquire_lock()?;
        let path = self.root.join("schedules/index.json");
        write_projection_locked(&self.root, &path, &encoded)
    }

    pub fn write_session_snapshot(
        &self,
        snapshot: &crate::model::SessionSnapshot,
    ) -> Result<(), AppError> {
        self.write_session_json(
            &snapshot.id,
            "snapshot.json",
            &serde_json::to_value(snapshot)
                .map_err(|_| AppError::new("state_encode", "Session could not be encoded."))?,
        )
    }

    pub fn read_session_results(
        &self,
        id: &str,
    ) -> Result<Vec<crate::workspace::ResultRecord>, AppError> {
        let results: Vec<crate::workspace::ResultRecord> =
            match self.read_session_data(id, "results.json") {
                Ok(results) => results,
                // A results projection may legitimately be absent after an event
                // commit; recovery rebuilds it from the durable event log.
                Err(error) if error.code == "state_missing" => Vec::new(),
                Err(error) => return Err(error),
            };
        if results.len() > 1000
            || results.iter().any(|result| {
                result.command_label.chars().count() > crate::workspace::MAX_COMMAND_LABEL_CHARS
                    || result.summary.chars().count() > crate::workspace::MAX_RESULT_SUMMARY_CHARS
            })
        {
            return Err(AppError::new(
                "state_bounds",
                "Results exceed safety limits.",
            ));
        }
        if results.iter().any(|result| {
            result.command_label.chars().any(char::is_control)
                || result.summary.chars().any(char::is_control)
                || result.artifact_path.as_ref().is_some_and(|path| {
                    crate::workspace::sanitize_artifact(path.clone()).as_deref()
                        != Some(path.as_str())
                })
                || result.artifact_sha256.as_ref().is_some_and(|digest| {
                    result.artifact_path.is_none()
                        || digest.len() != 64
                        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        }) {
            return Err(AppError::new(
                "state_corrupt",
                "Session results are invalid.",
            ));
        }
        Ok(results)
    }

    pub fn write_session_results(
        &self,
        id: &str,
        results: &[crate::workspace::ResultRecord],
    ) -> Result<(), AppError> {
        self.write_session_json(
            id,
            "results.json",
            &serde_json::to_value(results)
                .map_err(|_| AppError::new("state_encode", "Results could not be encoded."))?,
        )
    }

    fn read_session_data<T: serde::de::DeserializeOwned>(
        &self,
        id: &str,
        file: &str,
    ) -> Result<T, AppError> {
        if !valid_component(id) {
            return Err(AppError::new("state_invalid", "Invalid session identity."));
        }
        let path = self.root.join("sessions").join(id).join(file);
        let bytes = read_projection(&self.root, &path, MAX_EVENT_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| AppError::new("state_corrupt", "Session data is invalid."))
    }

    /// Upgrade a v1 workspace in place while retaining all unknown user fields.
    pub fn migrate_v1_to_v2(&self) -> Result<Value, AppError> {
        let _lock = self.acquire_lock()?;
        let path = self.root.join("workspace.json");
        let bytes = bounded_read(&path, MAX_EVENT_BYTES)?;
        let mut value: Value = serde_json::from_slice(&bytes).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Workspace state is corrupted and was left unchanged.",
            )
        })?;
        let object = value.as_object_mut().ok_or_else(|| {
            AppError::new("state_corrupt", "Workspace state must be a JSON object.")
        })?;
        match object.get("schemaVersion").and_then(Value::as_u64) {
            Some(1) => {}
            Some(2) => return Ok(value),
            _ => {
                return Err(AppError::new(
                    "state_version",
                    "Workspace state uses an unsupported schema version.",
                ))
            }
        }
        object.insert(
            "schemaVersion".into(),
            Value::from(WORKSPACE_SCHEMA_VERSION),
        );
        let settings = object
            .entry("settings")
            .or_insert_with(|| Value::Object(Map::new()));
        let settings_obj = settings.as_object_mut().ok_or_else(|| {
            AppError::new("state_corrupt", "Workspace settings must be an object.")
        })?;
        settings_obj
            .entry("locale")
            .or_insert_with(|| Value::String("en-US".into()));
        settings_obj
            .entry("safetyMode")
            .or_insert_with(|| Value::String("governed_developer".into()));
        settings_obj
            .entry("defaultRuntime")
            .or_insert_with(|| Value::String("codex-cli".into()));
        // Validate known fields before replacing the source; retain extension data.
        for key in ["providers", "projects", "ideas"] {
            object
                .entry(key)
                .or_insert_with(|| Value::Array(Vec::new()));
        }
        crate::state::decode_workspace_document(&value)?;
        let _: Settings = serde_json::from_value(value["settings"].clone())
            .map_err(|_| AppError::new("state_corrupt", "Invalid workspace settings."))?;
        let encoded = serde_json::to_vec_pretty(&value)
            .map_err(|_| AppError::new("state_encode", "Workspace state could not be encoded."))?;
        atomic_write_locked(&path, &encoded)?;
        Ok(value)
    }

    pub fn read_workspace(&self) -> Result<Value, AppError> {
        let bytes = read_projection(
            &self.root,
            &self.root.join("workspace.json"),
            MAX_EVENT_BYTES,
        )?;
        serde_json::from_slice(&bytes).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Workspace state is corrupted and was left unchanged.",
            )
        })
    }

    pub fn update_settings(&self, settings: &Settings) -> Result<Settings, AppError> {
        if !settings.is_valid() {
            return Err(AppError::new(
                "settings_invalid",
                "Workspace settings are invalid.",
            ));
        }
        let _lock = self.acquire_lock()?;
        let path = self.root.join("workspace.json");
        let bytes = bounded_read(&path, MAX_EVENT_BYTES)?;
        let mut document: Value = serde_json::from_slice(&bytes).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Workspace state is corrupted and was left unchanged.",
            )
        })?;
        document
            .as_object_mut()
            .ok_or_else(|| AppError::new("state_corrupt", "Workspace state must be an object."))?
            .insert(
                "settings".into(),
                serde_json::to_value(settings)
                    .map_err(|_| AppError::new("state_encode", "Settings could not be encoded."))?,
            );
        crate::state::decode_workspace_document(&document)?;
        let encoded = serde_json::to_vec_pretty(&document)
            .map_err(|_| AppError::new("state_encode", "Settings could not be encoded."))?;
        atomic_write_locked(&path, &encoded)?;
        Ok(settings.clone())
    }

    pub fn append_event(&self, event: &TaskEvent) -> Result<(), AppError> {
        let encoded = serde_json::to_vec(event)
            .map_err(|_| AppError::new("event_encode", "Task event could not be encoded."))?;
        if encoded.len() > MAX_MESSAGE_BYTES || encoded.len() > MAX_EVENT_BYTES {
            return Err(AppError::new(
                "event_bounds",
                "Task event exceeds the size limit.",
            ));
        }
        if !valid_component(&event.task_id) || !valid_component(&event.session_id) {
            return Err(AppError::new(
                "event_invalid",
                "Task event identity is required.",
            ));
        }
        event.validate().map_err(|_| {
            AppError::new(
                "event_version",
                "Task event uses an unsupported schema version.",
            )
        })?;
        // Hold the existing single-writer lock across read, bounds check and append.
        let _lock = self.acquire_lock()?;
        let path = self
            .root
            .join("sessions")
            .join(&event.session_id)
            .join("events.jsonl");
        let existing = match read_projection(&self.root, &path, MAX_EVENT_BYTES) {
            Ok(bytes) => bytes,
            Err(error) if error.code == "state_missing" => Vec::new(),
            Err(error) if error.code == "state_bounds" => {
                return Err(AppError::new(
                    "event_bounds",
                    "Session events exceed the total size limit.",
                ))
            }
            Err(error) => return Err(error),
        };
        // Older writers could leave a final line without a newline.  Normalize
        // that boundary before appending so replay never sees concatenated JSON.
        let separator_len = usize::from(!existing.is_empty() && !existing.ends_with(b"\n"));
        let line_len = separator_len + encoded.len() + 1;
        if existing.len().saturating_add(line_len) > MAX_EVENT_BYTES {
            return Err(AppError::new(
                "event_bounds",
                "Session events exceed the total size limit.",
            ));
        }
        let count = existing.iter().filter(|b| **b == b'\n').count()
            + usize::from(!existing.is_empty() && !existing.ends_with(b"\n"));
        if count >= MAX_SESSION_EVENTS {
            return Err(AppError::new(
                "event_bounds",
                "Session exceeds the event limit.",
            ));
        }
        let mut next = existing;
        if separator_len != 0 {
            next.push(b'\n');
        }
        next.extend_from_slice(&encoded);
        next.push(b'\n');
        // Replace the complete log atomically. This prevents a short write or
        // crash during append from leaving a truncated JSONL record.
        write_projection_locked(&self.root, &path, &next)
    }

    pub fn write_tool_recovery(
        &self,
        session_id: &str,
        recovery_id: &str,
        previous_text: Option<&str>,
        manifest: &Value,
    ) -> Result<(), AppError> {
        if !valid_component(session_id) || !valid_component(recovery_id) {
            return Err(AppError::new("state_invalid", "Invalid recovery identity."));
        }
        let manifest = serde_json::to_vec(manifest).map_err(|_| {
            AppError::new("state_encode", "Recovery manifest could not be encoded.")
        })?;
        if manifest.len() > MAX_MESSAGE_BYTES
            || previous_text.is_some_and(|text| text.len() > MAX_TOOL_RECOVERY_TEXT_BYTES)
        {
            return Err(AppError::new(
                "state_bounds",
                "Recovery data exceeds the size limit.",
            ));
        }
        let base = self
            .root
            .join("sessions")
            .join(session_id)
            .join("tool-recovery");
        let manifest_path = base.join(format!("{recovery_id}.manifest.json"));
        let content_path = base.join(format!("{recovery_id}.previous.txt"));
        let _lock = self.acquire_lock()?;
        let mut paths = vec![manifest_path];
        let mut payloads = vec![manifest.as_slice()];
        if let Some(previous_text) = previous_text {
            paths.push(content_path);
            payloads.push(previous_text.as_bytes());
        }
        let before: Vec<ProjectionPreimage> = paths
            .iter()
            .map(|path| capture_projection_preimage(&self.root, path))
            .collect::<Result<_, _>>()?;
        for path in &paths {
            ensure_projection_parent(&self.root, path)?;
        }
        persist_projections_with_writer(
            &paths,
            &payloads,
            &before,
            |path, payload| write_projection_locked(&self.root, path, payload),
            |path, preimage| restore_projection_preimage(&self.root, path, preimage),
        )
    }

    pub fn append_tool_receipt(&self, session_id: &str, receipt: &[u8]) -> Result<(), AppError> {
        self.append_tool_receipts(session_id, &[receipt.to_vec()])
    }

    pub fn append_tool_receipts(
        &self,
        session_id: &str,
        receipts: &[Vec<u8>],
    ) -> Result<(), AppError> {
        if !valid_component(session_id)
            || receipts.is_empty()
            || receipts
                .iter()
                .any(|receipt| receipt.is_empty() || receipt.len() > MAX_MESSAGE_BYTES)
        {
            return Err(AppError::new("state_invalid", "Invalid tool receipt."));
        }
        let _lock = self.acquire_lock()?;
        let path = self
            .root
            .join("sessions")
            .join(session_id)
            .join("tool-receipts.jsonl");
        let existing = match read_projection(&self.root, &path, MAX_TOOL_RECEIPT_BYTES) {
            Ok(bytes) => bytes,
            Err(error) if error.code == "state_missing" => Vec::new(),
            Err(error) => return Err(error),
        };
        let separator = usize::from(!existing.is_empty() && !existing.ends_with(b"\n"));
        let added = receipts
            .iter()
            .map(|receipt| receipt.len() + 1)
            .sum::<usize>();
        if existing.len().saturating_add(separator + added) > MAX_TOOL_RECEIPT_BYTES {
            return Err(AppError::new(
                "state_bounds",
                "Tool receipts exceed the size limit.",
            ));
        }
        let mut next = existing;
        if separator != 0 {
            next.push(b'\n');
        }
        for receipt in receipts {
            next.extend_from_slice(receipt);
            next.push(b'\n');
        }
        write_projection_locked(&self.root, &path, &next)
    }

    pub fn write_session_json(
        &self,
        session_id: &str,
        file_name: &str,
        value: &Value,
    ) -> Result<(), AppError> {
        if !valid_component(session_id) || !matches!(file_name, "snapshot.json" | "results.json") {
            return Err(AppError::new("state_invalid", "Unsupported session file."));
        }
        let encoded = serde_json::to_vec_pretty(value)
            .map_err(|_| AppError::new("state_encode", "Session data could not be encoded."))?;
        if encoded.len() > MAX_EVENT_BYTES {
            return Err(AppError::new(
                "state_bounds",
                "Session data exceeds the size limit.",
            ));
        }
        let path = self.root.join("sessions").join(session_id).join(file_name);
        self.write_projection(&path, &encoded)
    }

    pub fn write_session_index(&self, index: &SessionIndex) -> Result<(), AppError> {
        let encoded = serde_json::to_vec_pretty(index)
            .map_err(|_| AppError::new("state_encode", "Session index could not be encoded."))?;
        self.write_projection(&self.root.join("sessions/index.json"), &encoded)
    }

    /// Persist all projections for one session as a bounded, rollback-safe
    /// bundle.  The event log remains the commit record; this method is used
    /// for queue/projection writes that have no event to replay yet.
    pub fn persist_session_bundle(
        &self,
        snapshot: &crate::model::SessionSnapshot,
        results: &[crate::workspace::ResultRecord],
        index: &SessionIndex,
    ) -> Result<(), AppError> {
        if !valid_component(&snapshot.id) {
            return Err(AppError::new("state_invalid", "Invalid session identity."));
        }
        let snapshot_bytes = serde_json::to_vec_pretty(snapshot)
            .map_err(|_| AppError::new("state_encode", "Session data could not be encoded."))?;
        let results_bytes = serde_json::to_vec_pretty(results)
            .map_err(|_| AppError::new("state_encode", "Results could not be encoded."))?;
        let index_bytes = serde_json::to_vec_pretty(index)
            .map_err(|_| AppError::new("state_encode", "Session index could not be encoded."))?;
        for bytes in [&snapshot_bytes, &results_bytes, &index_bytes] {
            if bytes.len() > MAX_EVENT_BYTES {
                return Err(AppError::new(
                    "state_bounds",
                    "Session data exceeds the size limit.",
                ));
            }
        }
        let _lock = self.acquire_lock()?;
        let paths = [
            self.root
                .join("sessions")
                .join(&snapshot.id)
                .join("snapshot.json"),
            self.root
                .join("sessions")
                .join(&snapshot.id)
                .join("results.json"),
            self.root.join("sessions/index.json"),
        ];
        let bytes = [&snapshot_bytes[..], &results_bytes[..], &index_bytes[..]];
        // Capture every preimage before the first mutation. Unreadable state
        // is neither missing nor recoverable and must fail closed.
        let before: Vec<ProjectionPreimage> = paths
            .iter()
            .map(|path| capture_projection_preimage(&self.root, path))
            .collect::<Result<_, _>>()?;
        for path in &paths {
            ensure_projection_parent(&self.root, path)?;
        }
        persist_projections_with_writer(
            &paths,
            &bytes,
            &before,
            |path, payload| write_projection_locked(&self.root, path, payload),
            |path, preimage| restore_projection_preimage(&self.root, path, preimage),
        )
    }

    pub fn delete_session_bundle(
        &self,
        session_id: &str,
        index: &SessionIndex,
    ) -> Result<(), AppError> {
        if !valid_component(session_id)
            || index.schema_version != WORKSPACE_SCHEMA_VERSION
            || index.sessions.len() > 100
            || index
                .sessions
                .iter()
                .any(|session| !valid_component(&session.id) || session.id == session_id)
        {
            return Err(AppError::new(
                "state_invalid",
                "Session delete request is invalid.",
            ));
        }
        let index_bytes = serde_json::to_vec_pretty(index)
            .map_err(|_| AppError::new("state_encode", "Session index could not be encoded."))?;
        if index_bytes.len() > MAX_EVENT_BYTES {
            return Err(AppError::new(
                "state_bounds",
                "Session index exceeds its size limit.",
            ));
        }

        let _lock = self.acquire_lock()?;
        let session_dir = self.root.join("sessions").join(session_id);
        let layout = collect_session_delete_layout(&self.root, &session_dir)?;
        let quarantine_root = self.root.join(SESSION_DELETE_ROOT);
        if !validate_projection_directory(&self.root, &quarantine_root)? {
            std::fs::create_dir(&quarantine_root).map_err(|_| {
                AppError::new(
                    "state_permission",
                    "Session delete quarantine could not be created.",
                )
            })?;
        }
        if !validate_projection_directory(&self.root, &quarantine_root)? {
            return Err(projection_unreadable());
        }
        let quarantine_dir = quarantine_root.join(session_id);
        if validate_projection_directory(&self.root, &quarantine_dir)? {
            return Err(AppError::new(
                "state_write",
                "A pending session delete must be recovered first.",
            ));
        }

        let index_path = self.root.join("sessions/index.json");
        let mut projection_paths = Vec::with_capacity(layout.file_paths.len() + 1);
        projection_paths.push(index_path.clone());
        projection_paths.extend(layout.file_paths.iter().cloned());
        let before: Vec<ProjectionPreimage> = projection_paths
            .iter()
            .map(|path| capture_projection_preimage(&self.root, path))
            .collect::<Result<_, _>>()?;
        let total_bytes = before.iter().try_fold(0usize, |total, preimage| {
            let bytes = match preimage {
                ProjectionPreimage::Missing => 0,
                ProjectionPreimage::Readable(bytes) => bytes.len(),
            };
            total.checked_add(bytes).ok_or_else(|| {
                AppError::new("state_bounds", "Session delete exceeds the byte limit.")
            })
        })?;
        if total_bytes > MAX_SESSION_DELETE_BYTES {
            return Err(AppError::new(
                "state_bounds",
                "Session delete exceeds the byte limit.",
            ));
        }

        delete_session_projections_with_writer(
            SessionDeleteTransaction {
                index_path: &index_path,
                index_bytes: &index_bytes,
                session_dir: &session_dir,
                quarantine_dir: &quarantine_dir,
                file_paths: &layout.file_paths,
                directories: &layout.directories,
                before: &before,
            },
            |path, bytes| write_projection_locked(&self.root, path, bytes),
            |from, to| rename_projection_directory(&self.root, from, to),
            |path| {
                validate_projection_path(&self.root, path)?;
                std::fs::remove_file(path).map_err(|_| {
                    AppError::new("state_write", "Session data could not be removed safely.")
                })
            },
            |path| {
                if !validate_projection_directory(&self.root, path)? {
                    return Err(projection_unreadable());
                }
                std::fs::remove_dir(path).map_err(|_| {
                    AppError::new(
                        "state_write",
                        "Session directory could not be removed safely.",
                    )
                })
            },
            |path, preimage| {
                ensure_projection_parent(&self.root, path)?;
                restore_projection_preimage(&self.root, path, preimage)
            },
        )
    }

    pub(crate) fn recover_pending_session_deletes(
        &self,
        index: &SessionIndex,
    ) -> Result<(), AppError> {
        let _lock = self.acquire_lock()?;
        let quarantine_root = self.root.join(SESSION_DELETE_ROOT);
        if !validate_projection_directory(&self.root, &quarantine_root)? {
            return Ok(());
        }

        let mut pending = Vec::new();
        for entry in std::fs::read_dir(&quarantine_root).map_err(|_| projection_unreadable())? {
            let entry = entry.map_err(|_| projection_unreadable())?;
            let metadata =
                std::fs::symlink_metadata(entry.path()).map_err(|_| projection_unreadable())?;
            let session_id = entry
                .file_name()
                .to_str()
                .filter(|id| valid_component(id))
                .ok_or_else(projection_unreadable)?
                .to_owned();
            if crate::policy::is_reparse(&metadata) || !metadata.is_dir() {
                return Err(projection_unreadable());
            }
            if index
                .sessions
                .iter()
                .any(|session| session.id == session_id)
            {
                return Err(AppError::new(
                    "state_corrupt",
                    "Pending session delete conflicts with the session index.",
                ));
            }
            pending.push((session_id, entry.path()));
            if pending.len() > 100 {
                return Err(AppError::new(
                    "state_bounds",
                    "Pending session deletes exceed the recovery limit.",
                ));
            }
        }
        pending.sort_by(|left, right| left.0.cmp(&right.0));

        for (_, session_dir) in pending {
            let layout = collect_session_delete_layout(&self.root, &session_dir)?;
            for path in layout.file_paths {
                match std::fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => return Err(projection_unreadable()),
                    Ok(metadata) if crate::policy::is_reparse(&metadata) || !metadata.is_file() => {
                        return Err(projection_unreadable());
                    }
                    Ok(_) => {}
                }
                validate_projection_path(&self.root, &path)?;
                std::fs::remove_file(&path).map_err(|_| {
                    AppError::new(
                        "state_write",
                        "Pending session data could not be removed safely.",
                    )
                })?;
            }
            for directory in layout.directories {
                if !validate_projection_directory(&self.root, &directory)? {
                    return Err(projection_unreadable());
                }
                std::fs::remove_dir(&directory).map_err(|_| {
                    AppError::new(
                        "state_write",
                        "Pending session directory could not be removed safely.",
                    )
                })?;
            }
        }

        if !validate_projection_directory(&self.root, &quarantine_root)? {
            return Err(projection_unreadable());
        }
        if std::fs::read_dir(&quarantine_root)
            .map_err(|_| projection_unreadable())?
            .next()
            .is_none()
        {
            std::fs::remove_dir(&quarantine_root).map_err(|_| {
                AppError::new(
                    "state_write",
                    "Session delete quarantine could not be finalized.",
                )
            })?;
        }
        Ok(())
    }

    pub fn read_session_index(&self) -> Result<SessionIndex, AppError> {
        let path = self.root.join("sessions/index.json");
        let bytes = read_projection(&self.root, &path, MAX_EVENT_BYTES)?;
        let index: SessionIndex = serde_json::from_slice(&bytes).map_err(|_| {
            AppError::new(
                "state_corrupt",
                "Session index is corrupted and was left unchanged.",
            )
        })?;
        if index.schema_version != WORKSPACE_SCHEMA_VERSION {
            return Err(AppError::new(
                "state_version",
                "Session index uses an unsupported schema version.",
            ));
        }
        if index.sessions.len() > 100 || index.sessions.iter().any(|s| !valid_component(&s.id)) {
            return Err(AppError::new(
                "state_bounds",
                "Session index exceeds safety limits.",
            ));
        }
        Ok(index)
    }

    pub(crate) fn discover_session_ids(&self) -> Result<Vec<String>, AppError> {
        let directory = self.root.join("sessions");
        if !validate_projection_directory(&self.root, &directory)? {
            return Ok(Vec::new());
        }
        let entries = std::fs::read_dir(&directory).map_err(|_| projection_unreadable())?;
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| projection_unreadable())?;
            let metadata =
                std::fs::symlink_metadata(entry.path()).map_err(|_| projection_unreadable())?;
            if crate::policy::is_reparse(&metadata) {
                return Err(projection_unreadable());
            }
            if metadata.is_dir() {
                let id = entry.file_name().to_string_lossy().into_owned();
                if valid_component(&id) {
                    ids.push(id);
                }
            }
        }
        if !validate_projection_directory(&self.root, &directory)? {
            return Err(projection_unreadable());
        }
        Ok(ids)
    }

    pub fn read_events(&self, session_id: &str) -> Result<Vec<TaskEvent>, AppError> {
        if !valid_component(session_id) {
            return Err(AppError::new(
                "state_invalid",
                "Session identity is invalid.",
            ));
        }
        let path = self
            .root
            .join("sessions")
            .join(session_id)
            .join("events.jsonl");
        let bytes = read_projection(&self.root, &path, MAX_EVENT_BYTES).map_err(|error| {
            if error.code == "state_bounds" {
                AppError::new(
                    "event_bounds",
                    "Session events exceed the total size limit.",
                )
            } else {
                error
            }
        })?;
        let mut events: Vec<TaskEvent> = Vec::new();
        for line in bytes
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            if line.len() > MAX_MESSAGE_BYTES {
                return Err(AppError::new(
                    "event_bounds",
                    "Task event exceeds the message limit.",
                ));
            }
            events.push(serde_json::from_slice(line).map_err(|_| {
                AppError::new(
                    "state_corrupt",
                    "Session events are corrupted and were left unchanged.",
                )
            })?);
            events
                .last()
                .expect("just pushed")
                .validate()
                .map_err(|_| {
                    AppError::new(
                        "event_version",
                        "Task event uses an unsupported schema version.",
                    )
                })?;
            if events.len() > MAX_SESSION_EVENTS {
                return Err(AppError::new(
                    "event_bounds",
                    "Session exceeds the event limit.",
                ));
            }
        }
        Ok(events)
    }

    fn write_projection(&self, path: &Path, bytes: &[u8]) -> Result<(), AppError> {
        let _lock = self.acquire_lock()?;
        write_projection_locked(&self.root, path, bytes)
    }

    fn acquire_lock(&self) -> Result<std::fs::File, AppError> {
        ensure_storage_root(&self.root)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("workspace.json.lock"))
            .map_err(|_| AppError::new("state_lock", "State writer lock could not be opened."))?;
        lock.try_lock_exclusive()
            .map_err(|_| AppError::new("state_lock", "State is owned by another app instance."))?;
        Ok(lock)
    }
}

fn atomic_write_locked(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .map_err(|_: atomicwrites::Error<std::io::Error>| {
            AppError::new(
                "state_write",
                "State could not be replaced; existing data was preserved.",
            )
        })
}

fn bounded_read(path: &Path, max: usize) -> Result<Vec<u8>, AppError> {
    let file = std::fs::File::open(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::new("state_missing", "State file is missing.")
        } else {
            AppError::new("state_unreadable", "State could not be read.")
        }
    })?;
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| AppError::new("state_unreadable", "State could not be read."))?;
    if bytes.len() > max {
        return Err(AppError::new(
            "state_bounds",
            "State exceeds its size limit.",
        ));
    }
    Ok(bytes)
}

pub(crate) fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value != "."
        && value != ".."
        && !value
            .chars()
            .any(|character| character.is_control() || character == '/' || character == '\\')
}

impl Default for Storage {
    fn default() -> Self {
        Self::new(".")
    }
}

pub fn default_settings() -> Settings {
    Settings::default()
}

#[cfg(test)]
mod tests {
    use super::{
        atomic_write_locked, classify_projection_preimage,
        classify_projection_preimage_with_reparse, classify_storage_root_with_reparse,
        delete_session_projections_with_writer, persist_projections_with_writer,
        restore_projection_preimage, ProjectionPreimage, SessionDeleteTransaction,
    };
    use crate::state::AppError;

    #[test]
    fn existing_projection_with_not_found_read_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projection.json");
        std::fs::write(&path, b"before").unwrap();
        let error = classify_projection_preimage(
            || std::fs::symlink_metadata(&path),
            || Err(AppError::new("state_missing", "State file is missing.")),
        )
        .unwrap_err();

        assert_eq!(error.code, "state_unreadable");
    }

    #[test]
    fn reparse_projection_metadata_is_unreadable_via_deterministic_seam() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projection.json");
        std::fs::write(&path, b"before").unwrap();
        let read_called = std::cell::Cell::new(false);

        let error = classify_projection_preimage_with_reparse(
            || std::fs::symlink_metadata(&path),
            || {
                read_called.set(true);
                Ok(std::fs::read(&path).unwrap())
            },
            |_| true,
        )
        .unwrap_err();

        assert_eq!(error.code, "state_unreadable");
        assert!(!read_called.get());
    }

    #[test]
    fn reparse_storage_root_metadata_is_rejected_via_deterministic_seam() {
        let dir = tempfile::tempdir().unwrap();

        let error =
            classify_storage_root_with_reparse(|| std::fs::symlink_metadata(dir.path()), |_| true)
                .unwrap_err();

        assert_eq!(error.code, "state_unreadable");
    }

    #[test]
    #[cfg(unix)]
    fn owner_lock_rejects_linked_state_root_before_touching_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let linked_root = dir.path().join("linked-state");
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, &linked_root).unwrap();

        let error = super::Storage::new(&linked_root)
            .acquire_owner()
            .unwrap_err();

        assert_eq!(error.code, "state_unreadable");
        assert!(!target.join("backend.owner.lock").exists());
    }

    #[test]
    fn post_write_failure_restores_zero_byte_and_removes_new_projection() {
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            dir.path().join("snapshot.json"),
            dir.path().join("results.json"),
            dir.path().join("index.json"),
        ];
        std::fs::write(&paths[0], []).unwrap();
        let bytes = [
            b"snapshot-after".as_slice(),
            b"results-after".as_slice(),
            b"index-after".as_slice(),
        ];
        let before = [
            ProjectionPreimage::Readable(Vec::new()),
            ProjectionPreimage::Missing,
            ProjectionPreimage::Missing,
        ];
        let first_path = paths[0].clone();
        let second_path = paths[1].clone();
        let mut attempts = 0usize;
        let mut first_write_observed = false;
        let mut second_write_observed = false;

        let error = persist_projections_with_writer(
            &paths,
            &bytes,
            &before,
            |path, payload| {
                attempts += 1;
                if attempts == 3 {
                    first_write_observed = std::fs::read(&first_path).unwrap() == b"snapshot-after";
                    second_write_observed =
                        std::fs::read(&second_path).unwrap() == b"results-after";
                    return Err(AppError::new("injected_write", "Injected write failure."));
                }
                atomic_write_locked(path, payload)
            },
            |path, preimage| restore_projection_preimage(dir.path(), path, preimage),
        )
        .unwrap_err();

        assert_eq!(error.code, "injected_write");
        assert!(first_write_observed);
        assert!(second_write_observed);
        assert_eq!(std::fs::read(&paths[0]).unwrap(), Vec::<u8>::new());
        assert!(!paths[1].exists());
        assert!(!paths[2].exists());
    }

    #[test]
    fn rollback_failure_returns_fail_closed_error() {
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            dir.path().join("snapshot.json"),
            dir.path().join("results.json"),
        ];
        std::fs::write(&paths[0], b"snapshot-before").unwrap();
        let bytes = [b"snapshot-after".as_slice(), b"results-after".as_slice()];
        let before = [
            ProjectionPreimage::Readable(b"snapshot-before".to_vec()),
            ProjectionPreimage::Missing,
        ];
        let first_path = paths[0].clone();
        let mut attempts = 0usize;

        let error = persist_projections_with_writer(
            &paths,
            &bytes,
            &before,
            |path, payload| {
                attempts += 1;
                if attempts == 2 {
                    std::fs::remove_file(&first_path).unwrap();
                    std::fs::create_dir(&first_path).unwrap();
                    return Err(AppError::new("injected_write", "Injected write failure."));
                }
                atomic_write_locked(path, payload)
            },
            |path, preimage| restore_projection_preimage(dir.path(), path, preimage),
        )
        .unwrap_err();

        assert_eq!(error.code, "state_rollback_failed");
        assert!(first_path.is_dir());
    }

    #[test]
    fn delete_failure_restores_index_and_every_session_projection() {
        let dir = tempfile::tempdir().unwrap();
        let session_dir = dir.path().join("sessions/session-1");
        let recovery_dir = session_dir.join("tool-recovery");
        let quarantine_dir = dir.path().join("session-deletes/session-1");
        std::fs::create_dir_all(&recovery_dir).unwrap();
        std::fs::create_dir_all(quarantine_dir.parent().unwrap()).unwrap();
        let index_path = dir.path().join("sessions/index.json");
        let snapshot_path = session_dir.join("snapshot.json");
        let recovery_path = recovery_dir.join("one.manifest.json");
        std::fs::write(&index_path, b"index-before").unwrap();
        std::fs::write(&snapshot_path, b"snapshot-before").unwrap();
        std::fs::write(&recovery_path, b"recovery-before").unwrap();
        let files = [snapshot_path.clone(), recovery_path.clone()];
        let directories = [recovery_dir, session_dir.clone()];
        let before = [
            ProjectionPreimage::Readable(b"index-before".to_vec()),
            ProjectionPreimage::Readable(b"snapshot-before".to_vec()),
            ProjectionPreimage::Readable(b"recovery-before".to_vec()),
        ];
        let mut deletes = 0usize;

        let error = delete_session_projections_with_writer(
            SessionDeleteTransaction {
                index_path: &index_path,
                index_bytes: b"index-after",
                session_dir: &session_dir,
                quarantine_dir: &quarantine_dir,
                file_paths: &files,
                directories: &directories,
                before: &before,
            },
            atomic_write_locked,
            |from, to| {
                std::fs::rename(from, to)
                    .map_err(|_| AppError::new("state_write", "Directory rename failed."))
            },
            |path| {
                deletes += 1;
                if deletes == 2 {
                    return Err(AppError::new("injected_delete", "Injected delete failure."));
                }
                std::fs::remove_file(path)
                    .map_err(|_| AppError::new("state_write", "Projection delete failed."))
            },
            |path| {
                std::fs::remove_dir(path)
                    .map_err(|_| AppError::new("state_write", "Directory delete failed."))
            },
            |path, preimage| {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).unwrap();
                }
                restore_projection_preimage(dir.path(), path, preimage)
            },
        )
        .unwrap_err();

        assert_eq!(error.code, "injected_delete");
        assert_eq!(std::fs::read(index_path).unwrap(), b"index-before");
        assert_eq!(std::fs::read(snapshot_path).unwrap(), b"snapshot-before");
        assert_eq!(std::fs::read(recovery_path).unwrap(), b"recovery-before");
    }
}
