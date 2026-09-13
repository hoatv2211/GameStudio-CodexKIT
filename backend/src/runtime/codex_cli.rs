use super::{EventSink, RuntimeAdapter, RuntimeHandle, RuntimeRequest};
use crate::model::{TaskEvent, TaskEventKind};
use crate::policy::WorkspacePolicy;
use crate::process::spawn_process_tree;
use crate::state::AppError;
use chrono::Utc;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_LINE_BYTES: usize = 256 * 1024;
const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
const MAX_PROBE_OUTPUT_BYTES: u64 = 8 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodexCliProbe {
    pub status: &'static str,
    pub code: &'static str,
}

impl CodexCliProbe {
    fn ready() -> Self {
        Self {
            status: "ready",
            code: "runtime_ready",
        }
    }

    fn unavailable(code: &'static str) -> Self {
        Self {
            status: "unavailable",
            code,
        }
    }
}

/// Codex CLI process adapter. The child is invoked with direct argv only.
#[derive(Clone)]
pub struct CodexCliAdapter {
    program: PathBuf,
    thread_sink: Option<super::ThreadSink>,
    sync_started_for_tests: bool,
    sync_terminal_for_tests: bool,
}

impl Default for CodexCliAdapter {
    fn default() -> Self {
        Self {
            program: PathBuf::from("codex"),
            thread_sink: None,
            sync_started_for_tests: false,
            sync_terminal_for_tests: false,
        }
    }
}

impl CodexCliAdapter {
    pub fn validate(&self, request: &RuntimeRequest) -> Result<(), AppError> {
        WorkspacePolicy::validate_root(&request.project_root)?;
        validate_request(request)
    }

    /// Observe only whether the configured Codex executable can report a
    /// recognizable version. This never reads Codex configuration or auth,
    /// and never starts a model turn.
    pub fn probe(&self) -> CodexCliProbe {
        probe_program(&effective_program(&self.program))
    }

    /// Durable metadata callback runs on the output worker, never as a UI event.
    pub fn with_thread_sink(mut self, sink: super::ThreadSink) -> Self {
        self.thread_sink = Some(sink);
        self
    }
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn fixture_for_tests() -> Self {
        Self {
            program: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codex.cmd"),
            thread_sink: None,
            sync_started_for_tests: false,
            sync_terminal_for_tests: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn unavailable_for_tests() -> Self {
        Self {
            program: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/does-not-exist"),
            thread_sink: None,
            sync_started_for_tests: false,
            sync_terminal_for_tests: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn sync_started_for_tests() -> Self {
        Self {
            program: PathBuf::new(),
            thread_sink: None,
            sync_started_for_tests: true,
            sync_terminal_for_tests: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn sync_completed_for_tests() -> Self {
        Self {
            program: PathBuf::new(),
            thread_sink: None,
            sync_started_for_tests: true,
            sync_terminal_for_tests: true,
        }
    }
}

fn probe_program(program: &std::path::Path) -> CodexCliProbe {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return CodexCliProbe::unavailable("runtime_unavailable"),
    };
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return CodexCliProbe::unavailable("runtime_probe_timeout");
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return CodexCliProbe::unavailable("runtime_probe_failed");
            }
        }
    };
    if !status.success() {
        return CodexCliProbe::unavailable("runtime_probe_failed");
    }
    let Some(stdout) = child.stdout.take() else {
        return CodexCliProbe::unavailable("runtime_probe_failed");
    };
    let mut bounded = Vec::new();
    if stdout
        .take(MAX_PROBE_OUTPUT_BYTES + 1)
        .read_to_end(&mut bounded)
        .is_err()
        || bounded.len() as u64 > MAX_PROBE_OUTPUT_BYTES
    {
        return CodexCliProbe::unavailable("runtime_probe_failed");
    }
    if recognizable_codex_version(&bounded) {
        CodexCliProbe::ready()
    } else {
        CodexCliProbe::unavailable("runtime_probe_unrecognized")
    }
}

fn recognizable_codex_version(output: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(output) else {
        return false;
    };
    text.lines().any(|line| {
        let mut parts = line.split_whitespace();
        parts.next() == Some("codex-cli")
            && parts.next().is_some_and(|version| {
                !version.is_empty()
                    && version.len() <= 64
                    && version.as_bytes()[0].is_ascii_digit()
                    && version.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+' | b'_')
                    })
            })
            && parts.next().is_none()
    })
}

impl RuntimeAdapter for CodexCliAdapter {
    fn start(&self, request: RuntimeRequest, sink: EventSink) -> Result<RuntimeHandle, AppError> {
        let root = WorkspacePolicy::validate_root(&request.project_root)?;
        self.validate(&request)?;

        if self.sync_started_for_tests {
            sink(TaskEvent::new(
                request.task_id.clone(),
                request.session_id.clone(),
                1,
                Utc::now().to_rfc3339(),
                "codex-cli",
                TaskEventKind::TaskStarted,
            ));
            if self.sync_terminal_for_tests {
                sink(TaskEvent::new(
                    request.task_id,
                    request.session_id,
                    2,
                    Utc::now().to_rfc3339(),
                    "codex-cli",
                    TaskEventKind::TaskCompleted,
                ));
            }
            return Ok(RuntimeHandle::new(|| Ok(()), Arc::new(Mutex::new(None))));
        }

        let program = effective_program(&self.program);
        let mut command = Command::new(program);
        command.args([
            "exec",
            "--json",
            "--color",
            "never",
            "--sandbox",
            "workspace-write",
            "--approve-for-me",
            "-C",
        ]);
        command.arg(root.as_path());
        if let Some(model) = request.model.as_deref() {
            command.args(["--model", model]);
        }
        if let Some(id) = request.fork_thread_id.as_deref() {
            command.args(["fork", id]);
        } else if let Some(id) = request.resume_thread_id.as_deref() {
            command.args(["resume", id]);
        }
        command.arg("-");
        command
            .current_dir(root.as_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &request.environment {
            command.env(key, value);
        }
        let mut child = spawn_process_tree(&mut command)
            .map_err(|_| AppError::new("runtime_unavailable", "Codex CLI could not be started."))?;
        let mut stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                child.terminate_and_reap();
                return Err(AppError::new(
                    "runtime_stdin",
                    "Codex CLI input is unavailable.",
                ));
            }
        };
        if stdin
            .write_all(request.prompt.as_bytes())
            .and_then(|_| stdin.flush())
            .is_err()
        {
            drop(stdin);
            child.terminate_and_reap();
            return Err(AppError::new(
                "runtime_stdin",
                "Codex CLI prompt could not be delivered.",
            ));
        }
        drop(stdin);
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                child.terminate_and_reap();
                return Err(AppError::new(
                    "runtime_output",
                    "Codex CLI output is unavailable.",
                ));
            }
        };
        let stderr = match child.stderr.take() {
            Some(stderr) => stderr,
            None => {
                child.terminate_and_reap();
                return Err(AppError::new(
                    "runtime_output",
                    "Codex CLI diagnostics are unavailable.",
                ));
            }
        };
        let child = Arc::new(Mutex::new(Some(child)));
        let thread_id = Arc::new(Mutex::new(None));
        let mut emitter = Emitter::new(request, sink, thread_id.clone());
        emitter.thread_sink = self.thread_sink.clone();
        emitter.emit(TaskEventKind::TaskStarted);

        let stderr_ready = Arc::new(AtomicBool::new(false));
        let stderr_ready_thread = stderr_ready.clone();
        let stderr_thread = thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut buffer = [0u8; 8192];
            let mut seen = false;
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => seen = true,
                }
            }
            stderr_ready_thread.store(seen, Ordering::Release);
        });

        let worker_child = child.clone();
        let worker_emitter = emitter.clone();
        thread::spawn(move || {
            let read_result = consume_stdout(stdout, &worker_emitter);
            if read_result.is_err() {
                if let Ok(mut guard) = worker_child.lock() {
                    if let Some(process) = guard.as_mut() {
                        process.terminate_tree();
                    }
                }
            }
            let exit = worker_child
                .lock()
                .ok()
                .and_then(|mut guard| guard.take())
                .and_then(|mut process| process.wait().ok());
            let _ = stderr_thread.join();
            if stderr_ready.load(Ordering::Acquire) {
                worker_emitter.emit(TaskEventKind::RuntimeWarning {
                    code: "stderr_redacted".into(),
                    message: "Codex CLI emitted diagnostics that were redacted.".into(),
                });
            }
            if worker_emitter.is_cancelled() {
                return;
            }
            match exit {
                Some(status) if status.success() => match read_result {
                    Ok(false) => worker_emitter.complete(),
                    Ok(true) => {
                        worker_emitter.fail("runtime_event", "Codex CLI reported a failed turn.")
                    }
                    Err(()) => worker_emitter
                        .fail("output_bounds", "Codex CLI output exceeded a safety limit."),
                },
                Some(_) => worker_emitter.fail("runtime_exit", "Codex CLI exited unsuccessfully."),
                None => {
                    worker_emitter.fail("runtime_wait", "Codex CLI process could not be observed.")
                }
            }
        });

        Ok(RuntimeHandle::new(
            move || {
                if !emitter.begin_cancel() {
                    return Ok(());
                }
                if let Ok(mut guard) = child.lock() {
                    if let Some(process) = guard.as_mut() {
                        process.terminate_tree();
                    }
                }
                emitter.finish_cancel();
                Ok(())
            },
            thread_id,
        ))
    }
}

fn effective_program(program: &Path) -> PathBuf {
    if program == Path::new("codex") {
        resolve_codex_program()
    } else {
        program.to_path_buf()
    }
}

fn resolve_codex_program() -> PathBuf {
    resolve_codex_program_from(
        std::env::var_os("CODEX_CLI_PATH").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        std::env::var_os("APPDATA").map(PathBuf::from),
    )
}

fn resolve_codex_program_from(
    explicit: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
    roaming_app_data: Option<PathBuf>,
) -> PathBuf {
    if let Some(path) = explicit.filter(|path| path.is_file()) {
        return path;
    }

    #[cfg(windows)]
    {
        if let Some(root) = local_app_data {
            let root = root.join("OpenAI").join("Codex").join("bin");
            let mut candidates = std::fs::read_dir(root)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path().join("codex.exe"))
                .filter(|path| path.is_file())
                .collect::<Vec<_>>();
            candidates.sort_by(|left, right| right.cmp(left));
            if let Some(path) = candidates.into_iter().next() {
                return path;
            }
        }

        if let Some(root) = roaming_app_data {
            for name in ["codex.cmd", "codex.exe"] {
                let path = root.join("npm").join(name);
                if path.is_file() {
                    return path;
                }
            }
        }
    }

    PathBuf::from("codex")
}

#[derive(Clone)]
struct Emitter {
    task_id: String,
    session_id: String,
    sink: EventSink,
    state: Arc<Mutex<DeliveryState>>,
    thread_id: Arc<Mutex<Option<String>>>,
    thread_sink: Option<super::ThreadSink>,
}

struct DeliveryState {
    cancelled: bool,
    terminal: bool,
    sequence: u64,
    pending: VecDeque<TaskEvent>,
    delivering: bool,
}

impl Emitter {
    fn new(
        request: RuntimeRequest,
        sink: EventSink,
        thread_id: Arc<Mutex<Option<String>>>,
    ) -> Self {
        Self {
            task_id: request.task_id,
            session_id: request.session_id,
            sink,
            state: Arc::new(Mutex::new(DeliveryState {
                cancelled: false,
                terminal: false,
                sequence: 0,
                pending: VecDeque::new(),
                delivering: false,
            })),
            thread_id,
            thread_sink: None,
        }
    }
    fn emit(&self, kind: TaskEventKind) {
        let should_drain = {
            let mut state = self.state.lock().expect("runtime emitter lock");
            if state.cancelled || state.terminal {
                return;
            }
            self.enqueue(&mut state, kind)
        };
        if should_drain {
            self.drain();
        }
    }
    fn enqueue(&self, state: &mut DeliveryState, kind: TaskEventKind) -> bool {
        state.sequence = state
            .sequence
            .checked_add(1)
            .expect("runtime event sequence overflow");
        state.pending.push_back(TaskEvent::new(
            &self.task_id,
            &self.session_id,
            state.sequence,
            Utc::now().to_rfc3339(),
            "codex-cli",
            kind,
        ));
        if state.delivering {
            false
        } else {
            state.delivering = true;
            true
        }
    }
    fn drain(&self) {
        loop {
            let event = {
                let mut state = self.state.lock().expect("runtime emitter lock");
                match state.pending.pop_front() {
                    Some(event) => event,
                    None => {
                        state.delivering = false;
                        return;
                    }
                }
            };
            (self.sink)(event);
        }
    }
    fn complete(&self) {
        let should_drain = {
            let mut state = self.state.lock().expect("runtime emitter lock");
            if state.cancelled || state.terminal {
                return;
            }
            state.terminal = true;
            self.enqueue(&mut state, TaskEventKind::TaskCompleted)
        };
        if should_drain {
            self.drain();
        }
    }
    fn fail(&self, code: &str, message: &str) {
        let should_drain = {
            let mut state = self.state.lock().expect("runtime emitter lock");
            if state.cancelled || state.terminal {
                return;
            }
            state.terminal = true;
            self.enqueue(
                &mut state,
                TaskEventKind::TaskFailed {
                    code: code.into(),
                    message: message.into(),
                },
            )
        };
        if should_drain {
            self.drain();
        }
    }
    fn begin_cancel(&self) -> bool {
        let mut state = self.state.lock().expect("runtime emitter lock");
        if state.cancelled || state.terminal {
            return false;
        }
        state.cancelled = true;
        true
    }
    fn finish_cancel(&self) {
        let should_drain = {
            let mut state = self.state.lock().expect("runtime emitter lock");
            if !state.cancelled || state.terminal {
                return;
            }
            state.terminal = true;
            self.enqueue(&mut state, TaskEventKind::TaskCancelled)
        };
        if should_drain {
            self.drain();
        }
    }
    fn is_cancelled(&self) -> bool {
        self.state
            .lock()
            .map(|state| state.cancelled)
            .unwrap_or(true)
    }
    fn record_thread_id(&self, id: &str) -> Result<(), ()> {
        if self.is_cancelled() {
            return Ok(());
        }
        if let Some(sink) = &self.thread_sink {
            sink(id.to_owned()).map_err(|_| ())?;
        }
        if let Ok(mut known) = self.thread_id.lock() {
            *known = Some(id.to_owned());
        }
        Ok(())
    }
}

fn consume_stdout(stdout: impl Read, emitter: &Emitter) -> Result<bool, ()> {
    let mut reader = BufReader::new(stdout);
    let mut total = 0usize;
    let mut failed = false;
    loop {
        let mut line = Vec::new();
        match read_bounded_line(&mut reader, &mut line) {
            Ok(0) => return Ok(failed),
            Ok(_) => {}
            Err(()) => {
                emitter.emit(TaskEventKind::RuntimeWarning {
                    code: "output_bounds".into(),
                    message: "Codex CLI output exceeded a safety limit.".into(),
                });
                return Err(());
            }
        }
        total = total.saturating_add(line.len());
        if line.len() > MAX_LINE_BYTES || total > MAX_OUTPUT_BYTES {
            emitter.emit(TaskEventKind::RuntimeWarning {
                code: "output_bounds".into(),
                message: "Codex CLI output exceeded a safety limit.".into(),
            });
            return Err(());
        }
        let text = match std::str::from_utf8(&line) {
            Ok(value) => value.trim(),
            Err(_) => {
                emitter.emit(TaskEventKind::RuntimeWarning {
                    code: "unrecognized_output".into(),
                    message: "Codex CLI emitted non-UTF-8 output.".into(),
                });
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(_) => {
                emitter.emit(TaskEventKind::RuntimeWarning {
                    code: "unrecognized_output".into(),
                    message: "Codex CLI emitted an unrecognized output record.".into(),
                });
                continue;
            }
        };
        if value.get("type").and_then(Value::as_str) == Some("thread.started") {
            if let Some(id) = value.get("thread_id").and_then(Value::as_str) {
                if super::valid_thread_id(id) {
                    emitter.record_thread_id(id)?;
                }
            }
        }
        for kind in map_event(&value) {
            match kind {
                Mapped::Event(kind) => emitter.emit(kind),
                Mapped::Failed => failed = true,
            }
        }
    }
}

fn read_bounded_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> Result<usize, ()> {
    loop {
        let available = reader.fill_buf().map_err(|_| ())?;
        if available.is_empty() {
            return Ok(line.len());
        }
        let take = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|index| index + 1)
            .unwrap_or(available.len());
        if line.len().saturating_add(take) > MAX_LINE_BYTES {
            return Err(());
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if line.last() == Some(&b'\n') {
            return Ok(line.len());
        }
    }
}

#[allow(clippy::large_enum_variant)]
enum Mapped {
    Event(TaskEventKind),
    Failed,
}

fn map_event(value: &Value) -> Vec<Mapped> {
    let Some(event_type) = value.get("type").and_then(Value::as_str) else {
        return vec![warning()];
    };
    let item = value.get("item").and_then(Value::as_object);
    match event_type {
        "thread.started" => {
            if let Some(id) = value.get("thread_id").and_then(Value::as_str) {
                if id.len() <= 200 && !id.chars().any(char::is_control) { /* captured by caller below */
                }
            };
            vec![]
        }
        "turn.started" => vec![],
        "turn.completed" => vec![],
        "turn.failed" | "error" => vec![Mapped::Failed],
        "item.updated" | "item.delta" if item_type(item) == Some("agent_message") => {
            item_text(item)
                .map(|text| vec![Mapped::Event(TaskEventKind::AssistantDelta { text })])
                .unwrap_or_else(|| vec![warning()])
        }
        "item.completed" if item_type(item) == Some("agent_message") => item_text(item)
            .map(|text| vec![Mapped::Event(TaskEventKind::AssistantMessage { text })])
            .unwrap_or_else(|| vec![warning()]),
        "item.completed" if item_type(item) == Some("file_change") => {
            file_change_events(item).unwrap_or_else(|| vec![warning()])
        }
        "item.started" | "item.updated" | "item.completed"
            if matches!(item_type(item), Some("reasoning") | Some("todo_list")) =>
        {
            vec![]
        }
        "item.started" if is_tool(item) => tool_label(item)
            .map(|label| {
                vec![Mapped::Event(TaskEventKind::ToolStarted {
                    label,
                    call_id: None,
                    tool_name: None,
                    arguments_summary: None,
                    diff_preview: None,
                    truncated: None,
                })]
            })
            .unwrap_or_else(|| vec![warning()]),
        "item.completed" if is_tool(item) => tool_label(item)
            .map(|label| {
                let mut events = vec![Mapped::Event(TaskEventKind::ToolFinished {
                    label: label.clone(),
                    status: item
                        .and_then(|value| value.get("status"))
                        .and_then(Value::as_str)
                        .unwrap_or("completed")
                        .into(),
                    call_id: None,
                    tool_name: None,
                    summary: None,
                    diff_preview: None,
                    duration_ms: None,
                    truncated: None,
                })];
                if item_type(item) == Some("command_execution") {
                    if let Some(exit_code) = item
                        .and_then(|v| v.get("exit_code"))
                        .and_then(Value::as_i64)
                        .and_then(|code| i32::try_from(code).ok())
                    {
                        events.push(Mapped::Event(TaskEventKind::CommandResult {
                            command: label,
                            exit_code,
                            artifact_path: item
                                .and_then(|v| v.get("artifact_path"))
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            artifact_sha256: None,
                            duration_ms: None,
                            summary: None,
                            truncated: None,
                            source: Some(crate::model::CommandResultSource::Runtime),
                        }));
                    } else {
                        events.push(warning());
                    }
                }
                events
            })
            .unwrap_or_else(|| vec![warning()]),
        _ => vec![warning()],
    }
}

fn item_type(item: Option<&serde_json::Map<String, Value>>) -> Option<&str> {
    item.and_then(|value| value.get("type"))
        .and_then(Value::as_str)
}
fn item_text(item: Option<&serde_json::Map<String, Value>>) -> Option<String> {
    item.and_then(|value| value.get("text"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}
fn is_tool(item: Option<&serde_json::Map<String, Value>>) -> bool {
    matches!(
        item_type(item),
        Some("command_execution") | Some("mcp_tool_call")
    )
}
fn tool_label(item: Option<&serde_json::Map<String, Value>>) -> Option<String> {
    item.and_then(|value| value.get("command").or_else(|| value.get("tool_name")))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn file_change_events(item: Option<&serde_json::Map<String, Value>>) -> Option<Vec<Mapped>> {
    let changes = item?.get("changes")?.as_array()?;
    if changes.is_empty() || changes.len() > 100 {
        return None;
    }
    changes
        .iter()
        .map(|change| {
            let path = change.get("path")?.as_str()?;
            let path = crate::tool_broker::canonical_project_relative_path(path, false)
                .ok()
                .flatten()?;
            let raw_kind = change
                .get("kind")
                .or_else(|| change.get("status"))?
                .as_str()?;
            let kind = match raw_kind {
                "add" | "added" | "create" | "created" => "added",
                "update" | "updated" | "modify" | "modified" => "modified",
                "delete" | "deleted" | "remove" | "removed" => "deleted",
                "rename" | "renamed" | "move" | "moved" => "renamed",
                _ => return None,
            };
            Some(Mapped::Event(TaskEventKind::FileChangeObserved {
                path,
                kind: kind.into(),
            }))
        })
        .collect()
}
fn warning() -> Mapped {
    Mapped::Event(TaskEventKind::RuntimeWarning {
        code: "unrecognized_output".into(),
        message: "Codex CLI emitted an unrecognized output record.".into(),
    })
}

fn validate_request(request: &RuntimeRequest) -> Result<(), AppError> {
    let valid = |value: &str, max: usize| {
        !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
    };
    if !valid(&request.task_id, 200)
        || !valid(&request.session_id, 200)
        || request.prompt.len() > 256 * 1024
        || request
            .resume_thread_id
            .as_deref()
            .is_some_and(|id| !super::valid_thread_id(id))
        || request
            .fork_thread_id
            .as_deref()
            .is_some_and(|id| !super::valid_thread_id(id))
        || (request.resume_thread_id.is_some() && request.fork_thread_id.is_some())
    {
        return Err(AppError::new(
            "runtime_request",
            "Runtime request is outside safety limits.",
        ));
    }
    if request
        .model
        .as_deref()
        .is_some_and(|value| !valid(value, 200) || value.starts_with('-') || value.trim() != value)
    {
        return Err(AppError::new(
            "runtime_request",
            "Runtime model is invalid.",
        ));
    }
    for (key, value) in &request.environment {
        if !key.starts_with("FAKE_CODEX_")
            || key.contains('=')
            || key.chars().any(char::is_control)
            || value.chars().any(char::is_control)
            || key.len() > 100
            || value.len() > 4096
            || key.eq_ignore_ascii_case("PATH")
            || key.eq_ignore_ascii_case("CODEX_HOME")
            || key.to_ascii_uppercase().contains("KEY")
            || key.to_ascii_uppercase().contains("TOKEN")
        {
            return Err(AppError::new(
                "runtime_environment",
                "Runtime environment override is not allowed.",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod probe_tests {
    use super::{probe_program, recognizable_codex_version, resolve_codex_program_from};
    use std::path::PathBuf;

    #[test]
    fn recognizes_only_bounded_codex_cli_version_lines() {
        assert!(recognizable_codex_version(b"codex-cli 0.147.0\n"));
        assert!(recognizable_codex_version(b"codex-cli 1.2.3-beta+1\n"));
        assert!(!recognizable_codex_version(b"codex 0.147.0\n"));
        assert!(!recognizable_codex_version(b"codex-cli unknown\n"));
        assert!(!recognizable_codex_version(b"codex-cli 0.147.0 extra\n"));
        assert!(!recognizable_codex_version(&[0xff, 0xfe]));
    }

    #[cfg(windows)]
    fn write_probe_script(body: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("codex-probe.cmd");
        std::fs::write(&path, format!("@echo off\r\n{body}\r\n")).unwrap();
        (dir, path)
    }

    #[cfg(unix)]
    fn write_probe_script(body: &str) -> (tempfile::TempDir, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("codex-probe.sh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        (dir, path)
    }

    #[test]
    fn probe_reports_recognized_and_malformed_processes() {
        #[cfg(windows)]
        let ready_body = "echo codex-cli 0.147.0";
        #[cfg(not(windows))]
        let ready_body = "printf 'codex-cli 0.147.0\\n'";
        let (_ready_dir, ready) = write_probe_script(ready_body);
        assert_eq!(probe_program(&ready).status, "ready");
        assert_eq!(probe_program(&ready).code, "runtime_ready");

        #[cfg(windows)]
        let malformed_body = "echo not-codex";
        #[cfg(not(windows))]
        let malformed_body = "printf 'not-codex\\n'";
        let (_malformed_dir, malformed) = write_probe_script(malformed_body);
        assert_eq!(probe_program(&malformed).status, "unavailable");
        assert_eq!(probe_program(&malformed).code, "runtime_probe_unrecognized");
    }

    #[test]
    fn probe_reports_missing_and_nonzero_processes() {
        let missing = PathBuf::from("this-codex-probe-does-not-exist");
        assert_eq!(probe_program(&missing).code, "runtime_unavailable");

        #[cfg(windows)]
        let failed_body = "exit /b 7";
        #[cfg(not(windows))]
        let failed_body = "exit 7";
        let (_failed_dir, failed) = write_probe_script(failed_body);
        assert_eq!(probe_program(&failed).status, "unavailable");
        assert_eq!(probe_program(&failed).code, "runtime_probe_failed");
    }

    #[cfg(windows)]
    #[test]
    fn resolves_root_codex_without_requiring_the_packaged_app_path() {
        let data = tempfile::tempdir().unwrap();
        let explicit = data.path().join("explicit/codex.exe");
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();
        std::fs::write(&explicit, b"").unwrap();
        let desktop = data.path().join("local/OpenAI/Codex/bin/0.147.0/codex.exe");
        std::fs::create_dir_all(desktop.parent().unwrap()).unwrap();
        std::fs::write(&desktop, b"").unwrap();
        let npm = data.path().join("roaming/npm/codex.cmd");
        std::fs::create_dir_all(npm.parent().unwrap()).unwrap();
        std::fs::write(&npm, b"").unwrap();

        assert_eq!(
            resolve_codex_program_from(
                Some(explicit.clone()),
                Some(data.path().join("local")),
                Some(data.path().join("roaming")),
            ),
            explicit,
        );
        assert_eq!(
            resolve_codex_program_from(
                None,
                Some(data.path().join("local")),
                Some(data.path().join("roaming")),
            ),
            desktop,
        );
        std::fs::remove_file(&desktop).unwrap();
        assert_eq!(
            resolve_codex_program_from(
                None,
                Some(data.path().join("local")),
                Some(data.path().join("roaming")),
            ),
            npm,
        );
        std::fs::remove_file(&npm).unwrap();
        assert_eq!(
            resolve_codex_program_from(
                None,
                Some(data.path().join("local")),
                Some(data.path().join("roaming")),
            ),
            PathBuf::from("codex"),
        );
    }
}
