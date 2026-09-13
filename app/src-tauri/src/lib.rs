use game_studio_backend::backend::*;
use game_studio_backend::provider::ProbeResult;
use game_studio_backend::state::{
    AppError, IdeaBrief, IdeaInput, ProjectRecord, ProviderInput, ProviderPreset,
};
use game_studio_backend::workspace::{ChangeRecord, FileEntry, ResultRecord, TextPreview};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use tauri::{Emitter, Manager};

pub const TASK_EVENT_CHANNEL: &str = "game-studio://task-event";

pub fn catalog_root_from_resource_dir(resource_dir: &Path) -> PathBuf {
    resource_dir.join("catalog")
}

fn development_catalog_root() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        if root.join("registry/capabilities.yaml").is_file() {
            return Some(root);
        }
    }
    None
}

/// Select an explicit state root for disposable native fixtures and CI.
///
/// The override is opt-in, must be absolute, and still passes through the
/// backend storage root/reparse validation before any state is created.
fn parse_data_root_override(raw: Option<std::ffi::OsString>) -> Result<Option<PathBuf>, AppError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let raw = raw
        .into_string()
        .map_err(|_| AppError::new("state_path", "Application data directory is invalid."))?;
    let path = PathBuf::from(raw.trim());
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return Err(AppError::new(
            "state_path",
            "Application data directory must be an absolute path.",
        ));
    }
    Ok(Some(path))
}

pub fn data_root_override() -> Result<Option<PathBuf>, AppError> {
    parse_data_root_override(std::env::var_os("GAME_STUDIO_APP_DATA_DIR"))
}

#[cfg(test)]
mod tests {
    use super::parse_data_root_override;
    use std::ffi::OsString;

    #[test]
    fn data_root_override_requires_an_absolute_non_empty_path() {
        assert!(parse_data_root_override(Some(OsString::from("fixture"))).is_err());
        assert!(parse_data_root_override(Some(OsString::from("   "))).is_err());
        assert!(
            parse_data_root_override(Some(OsString::from(r"D:\fixtures\game-studio",)))
                .unwrap()
                .is_some()
        );
    }
}

pub struct HostAccess<T> {
    inner: RwLock<T>,
}

impl<T> HostAccess<T> {
    pub fn new(value: T) -> Self {
        Self {
            inner: RwLock::new(value),
        }
    }

    pub fn read(&self) -> Result<RwLockReadGuard<'_, T>, AppError> {
        self.inner.read().map_err(|_| state_lock_error())
    }

    pub fn write(&self) -> Result<RwLockWriteGuard<'_, T>, AppError> {
        self.inner.write().map_err(|_| state_lock_error())
    }
}

fn state_lock_error() -> AppError {
    AppError::new("state_lock", "Workspace state is temporarily unavailable.")
}

pub struct AppState {
    backend: HostAccess<Result<GameStudioBackend, AppError>>,
}

pub async fn offload<F, T>(operation: F) -> Result<T, AppError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(|_| AppError::new("worker_failed", "Diagnostic worker failed."))
}

async fn with_backend_shared<T, F>(app: tauri::AppHandle, operation: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce(&GameStudioBackend) -> Result<T, AppError> + Send + 'static,
{
    offload(move || {
        let state = app.state::<AppState>();
        let backend = state.backend.read()?;
        operation(backend.as_ref().map_err(|error| error.clone())?)
    })
    .await?
}

async fn with_backend_exclusive<T, F>(app: tauri::AppHandle, operation: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce(&mut GameStudioBackend) -> Result<T, AppError> + Send + 'static,
{
    offload(move || {
        let state = app.state::<AppState>();
        let mut backend = state.backend.write()?;
        operation(backend.as_mut().map_err(|error| error.clone())?)
    })
    .await?
}

macro_rules! query_command {
    ($name:ident, $response:ty) => {
        #[tauri::command]
        async fn $name(app: tauri::AppHandle) -> Result<$response, AppError> {
            with_backend_shared(app, |backend| backend.$name()).await
        }
    };
}
macro_rules! shared_request_command {
    ($name:ident, $argument:ident: $request:ty, $response:ty) => {
        #[tauri::command]
        async fn $name($argument: $request, app: tauri::AppHandle) -> Result<$response, AppError> {
            with_backend_shared(app, move |backend| backend.$name($argument)).await
        }
    };
}
macro_rules! exclusive_request_command {
    ($name:ident, $argument:ident: $request:ty, $response:ty) => {
        #[tauri::command]
        async fn $name($argument: $request, app: tauri::AppHandle) -> Result<$response, AppError> {
            with_backend_exclusive(app, move |backend| backend.$name($argument)).await
        }
    };
}
query_command!(load_workspace, WorkspaceSnapshot);
shared_request_command!(get_milestone_plan, request: game_studio_backend::milestones::PlanRequest, game_studio_backend::milestones::MilestonePlan);
exclusive_request_command!(save_milestone_plan, request: game_studio_backend::milestones::SavePlanRequest, game_studio_backend::milestones::MilestonePlan);
query_command!(get_backend_health, BackendHealthSnapshot);
query_command!(list_runtimes, Vec<RuntimeInfo>);
query_command!(list_skill_catalog, Vec<SkillCatalogEntry>);
query_command!(
    list_expert_roles,
    Vec<game_studio_backend::expert_roles::ExpertRole>
);
query_command!(
    list_scheduled_tasks,
    Vec<game_studio_backend::schedules::ScheduledTaskView>
);
query_command!(list_sessions, Vec<SessionView>);
exclusive_request_command!(save_provider, input: ProviderInput, ProviderPreset);
exclusive_request_command!(update_settings, request: UpdateSettingsRequest, game_studio_backend::model::Settings);
exclusive_request_command!(add_idea, input: IdeaInput, IdeaBrief);
exclusive_request_command!(register_project, request: RegisterProjectRequest, ProjectRecord);
shared_request_command!(probe_provider, request: ProviderProbeInput, ProbeResult);
shared_request_command!(probe_mcp, request: McpProbeInput, ProbeResult);
exclusive_request_command!(
    create_scheduled_task,
    request: CreateScheduledTaskRequest,
    game_studio_backend::schedules::ScheduledTaskView
);
exclusive_request_command!(
    update_scheduled_task,
    request: UpdateScheduledTaskRequest,
    game_studio_backend::schedules::ScheduledTaskView
);
exclusive_request_command!(
    cancel_scheduled_task,
    request: CancelScheduledTaskRequest,
    game_studio_backend::schedules::ScheduledTaskView
);
exclusive_request_command!(create_session, request: CreateSessionRequest, SessionView);
exclusive_request_command!(update_session, request: UpdateSessionRequest, SessionView);
exclusive_request_command!(fork_session, request: ForkSessionRequest, SessionView);
exclusive_request_command!(delete_session, request: DeleteSessionRequest, ());
exclusive_request_command!(create_work_packet, request: CreateWorkPacketRequest, game_studio_backend::work_packet::WorkPacket);
shared_request_command!(get_work_packet, request: WorkPacketRequest, game_studio_backend::work_packet::WorkPacket);
shared_request_command!(list_work_packets, request: game_studio_backend::backend::ListWorkPacketsRequest, Vec<game_studio_backend::work_packet::WorkPacket>);
exclusive_request_command!(start_work_packet, request: StartWorkPacketRequest, TaskStarted);
exclusive_request_command!(retry_work_packet, request: StartWorkPacketRequest, TaskStarted);
exclusive_request_command!(verify_work_packet, request: game_studio_backend::backend::VerifyWorkPacketRequest, game_studio_backend::work_packet::WorkPacket);
shared_request_command!(read_packet_artifact, request: game_studio_backend::backend::ReadPacketArtifactRequest, TextPreview);
exclusive_request_command!(start_task, request: StartTaskRequest, TaskStarted);
exclusive_request_command!(send_session_turn, request: StartTaskRequest, TaskStarted);
shared_request_command!(cancel_task, request: CancelTaskRequest, ());
shared_request_command!(respond_tool_approval, request: RespondToolApprovalRequest, ());
shared_request_command!(list_project_files, request: ProjectFilesRequest, Vec<FileEntry>);
shared_request_command!(read_project_file, request: ReadProjectFileRequest, TextPreview);
shared_request_command!(get_session_changes, request: SessionRequest, Vec<ChangeRecord>);
shared_request_command!(get_session_results, request: SessionRequest, Vec<ResultRecord>);

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let catalog_root = app
                .path()
                .resource_dir()
                .ok()
                .map(|root| catalog_root_from_resource_dir(&root))
                .filter(|root| root.join("registry/capabilities.yaml").is_file())
                .or_else(development_catalog_root);
            let backend = data_root_override()
                .and_then(|override_root| {
                    override_root.map(Ok).unwrap_or_else(|| {
                        app.path().app_data_dir().map_err(|_| {
                            AppError::new(
                                "state_path",
                                "Application data directory is unavailable.",
                            )
                        })
                    })
                })
                .and_then(|path| {
                    let sink = Arc::new(move |event| {
                        let _ = handle.emit(TASK_EVENT_CHANNEL, event);
                    });
                    match catalog_root {
                        Some(root) => GameStudioBackend::open_with_catalog_root(path, root, sink),
                        None => GameStudioBackend::open(path, sink),
                    }
                });
            app.manage(AppState {
                backend: HostAccess::new(backend),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_workspace,
            get_milestone_plan,
            save_milestone_plan,
            update_settings,
            save_provider,
            add_idea,
            register_project,
            probe_provider,
            probe_mcp,
            list_runtimes,
            get_backend_health,
            list_skill_catalog,
            list_expert_roles,
            list_scheduled_tasks,
            create_scheduled_task,
            update_scheduled_task,
            cancel_scheduled_task,
            create_session,
            update_session,
            fork_session,
            delete_session,
            create_work_packet,
            get_work_packet,
            list_work_packets,
            start_work_packet,
            retry_work_packet,
            verify_work_packet,
            read_packet_artifact,
            list_sessions,
            start_task,
            cancel_task,
            send_session_turn,
            respond_tool_approval,
            list_project_files,
            read_project_file,
            get_session_changes,
            get_session_results,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Game Studio desktop");
}
