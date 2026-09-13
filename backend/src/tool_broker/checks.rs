use crate::policy::{CanonicalProjectRoot, WorkspacePolicy};
use crate::process::spawn_process_tree;
use crate::state::AppError;
use crate::tool_broker::CheckId;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_CHECK_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_CHECK_LOCAL_OUTPUT_BYTES: usize = 1024 * 1024;
pub const MAX_CHECK_PROVIDER_OUTPUT_BYTES: usize = 64 * 1024;
const READER_DRAIN_GRACE: Duration = Duration::from_secs(1);

/// Backend-owned executable and argument profile. Providers can select only its ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckProfile {
    pub program: &'static str,
    pub args: &'static [&'static str],
}

pub fn check_profile(check_id: CheckId) -> CheckProfile {
    match check_id {
        CheckId::GitStatus => CheckProfile {
            program: "git",
            args: &["status", "--short"],
        },
        CheckId::CargoTestWorkspace => CheckProfile {
            program: "cargo",
            args: &["test", "--workspace", "--locked"],
        },
        CheckId::PythonUnittest => CheckProfile {
            program: "python",
            args: &[
                "-B",
                "-m",
                "unittest",
                "discover",
                "-s",
                "tests",
                "-p",
                "test_*.py",
            ],
        },
    }
}

#[derive(Clone, Default)]
pub struct CheckCancellation(Arc<AtomicBool>);

impl CheckCancellation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckTermination {
    Completed,
    Cancelled,
    TimedOut,
    OutputLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderOutput {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub check_id: CheckId,
    pub exit_code: Option<i32>,
    pub duration: Duration,
    pub termination: CheckTermination,
    pub local_output_truncated: bool,
    pub provider_output: ProviderOutput,
}

/// Run a closed check profile from a revalidated project root.
pub fn run_project_check(
    root: &CanonicalProjectRoot,
    check_id: CheckId,
    cancellation: &CheckCancellation,
) -> Result<CheckResult, AppError> {
    run_project_check_internal(root, check_id, cancellation, DEFAULT_CHECK_TIMEOUT, None)
}

/// Testable bounded variant; production callers always use `DEFAULT_CHECK_TIMEOUT`.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn run_project_check_with_timeout(
    root: &CanonicalProjectRoot,
    check_id: CheckId,
    cancellation: &CheckCancellation,
    timeout: Duration,
) -> Result<CheckResult, AppError> {
    run_project_check_internal(root, check_id, cancellation, timeout, None)
}

/// Deterministic integration-test seam for the monitor-error containment path.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn run_project_check_with_forced_monitor_error(
    root: &CanonicalProjectRoot,
    check_id: CheckId,
    cancellation: &CheckCancellation,
) -> Result<CheckResult, AppError> {
    run_project_check_internal(
        root,
        check_id,
        cancellation,
        DEFAULT_CHECK_TIMEOUT,
        Some(Duration::from_millis(100)),
    )
}

fn run_project_check_internal(
    root: &CanonicalProjectRoot,
    check_id: CheckId,
    cancellation: &CheckCancellation,
    timeout: Duration,
    forced_monitor_error_after: Option<Duration>,
) -> Result<CheckResult, AppError> {
    if cancellation.is_cancelled() {
        return Ok(cancelled_result(check_id));
    }
    if timeout.is_zero() || timeout > DEFAULT_CHECK_TIMEOUT {
        return Err(AppError::new(
            "tool_check_timeout_invalid",
            "The approved check timeout is invalid.",
        ));
    }
    WorkspacePolicy::revalidate_root(root)?;
    let profile = check_profile(check_id);
    let program = resolve_direct_program(profile.program)?;

    let mut command = Command::new(program);
    command
        .args(profile.args)
        .current_dir(root.as_path())
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    set_minimal_environment(&mut command);

    // Root identity is checked again at the final boundary before spawning.
    WorkspacePolicy::revalidate_root(root)?;
    let mut child = spawn_process_tree(&mut command).map_err(|_| {
        AppError::new(
            "tool_check_unavailable",
            "The approved check could not start.",
        )
    })?;
    let stdout = child.stdout.take().ok_or_else(|| {
        child.terminate_and_reap();
        AppError::new(
            "tool_check_output",
            "The approved check output is unavailable.",
        )
    })?;
    let stderr = child.stderr.take().ok_or_else(|| {
        child.terminate_and_reap();
        AppError::new(
            "tool_check_output",
            "The approved check diagnostics are unavailable.",
        )
    })?;

    let output = Arc::new(Mutex::new(BoundedOutput::default()));
    let overflow = Arc::new(AtomicBool::new(false));
    let stdout_reader = read_output(stdout, output.clone(), overflow.clone());
    let stderr_reader = read_output(stderr, output.clone(), overflow.clone());
    let started = Instant::now();

    let mut termination = None;
    let mut exit_code = None;
    let mut monitor_error = None;
    let mut contained_at = None;
    loop {
        // Completion of the direct child is not completion of the check while
        // descendants can retain inherited stdout/stderr handles.
        if cancellation.is_cancelled() && termination != Some(CheckTermination::Cancelled) {
            exit_code = terminate_and_reap(&mut child);
            termination = Some(CheckTermination::Cancelled);
            contained_at = Some(Instant::now());
        } else if overflow.load(Ordering::Acquire)
            && termination != Some(CheckTermination::OutputLimit)
        {
            exit_code = terminate_and_reap(&mut child);
            termination = Some(CheckTermination::OutputLimit);
            contained_at = Some(Instant::now());
        } else if started.elapsed() >= timeout && termination != Some(CheckTermination::TimedOut) {
            exit_code = terminate_and_reap(&mut child);
            termination = Some(CheckTermination::TimedOut);
            contained_at = Some(Instant::now());
        } else if stdout_reader.failed() || stderr_reader.failed() {
            if termination.is_none() {
                exit_code = terminate_and_reap(&mut child);
                termination = Some(CheckTermination::OutputLimit);
                contained_at = Some(Instant::now());
            }
            monitor_error.get_or_insert_with(|| {
                AppError::new(
                    "tool_check_output",
                    "The approved check output could not be read.",
                )
            });
        } else if forced_monitor_error_after.is_some_and(|after| started.elapsed() >= after) {
            if termination.is_none() {
                exit_code = terminate_and_reap(&mut child);
                termination = Some(CheckTermination::OutputLimit);
                contained_at = Some(Instant::now());
            }
            monitor_error.get_or_insert_with(|| {
                AppError::new(
                    "tool_check_wait",
                    "The approved check could not be observed.",
                )
            });
        }
        if termination.is_none() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_code = status.code();
                    // A direct child may exit while descendants retain its pipes.
                    // End the containment boundary before waiting for readers.
                    child.terminate_tree();
                    let _ = child.wait();
                    termination = Some(CheckTermination::Completed);
                    contained_at = Some(Instant::now());
                }
                Ok(None) => {}
                Err(_) => {
                    exit_code = terminate_and_reap(&mut child);
                    monitor_error = Some(AppError::new(
                        "tool_check_wait",
                        "The approved check could not be observed.",
                    ));
                    termination = Some(CheckTermination::OutputLimit);
                    contained_at = Some(Instant::now());
                }
            }
        }
        if termination.is_some() && stdout_reader.done() && stderr_reader.done() {
            break;
        }
        if contained_at.is_some_and(|at| at.elapsed() >= READER_DRAIN_GRACE) {
            monitor_error.get_or_insert_with(|| {
                AppError::new(
                    "tool_check_output",
                    "The approved check output could not be drained safely.",
                )
            });
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let readers_drained = stdout_reader.done() && stderr_reader.done();
    if readers_drained && join_reader_workers(stdout_reader, stderr_reader) {
        monitor_error.get_or_insert_with(|| {
            AppError::new(
                "tool_check_output",
                "The approved check output worker failed.",
            )
        });
    }
    if let Some(error) = monitor_error {
        return Err(error);
    }
    let output = output.lock().expect("bounded process output lock");
    let text = String::from_utf8_lossy(&output.bytes).into_owned();

    let termination = match termination {
        Some(termination) => termination,
        None => {
            child.terminate_and_reap();
            return Err(AppError::new(
                "tool_check_wait",
                "The approved check ended without a process result.",
            ));
        }
    };
    let mut provider_output = redact_provider_output(&text);
    provider_output.truncated |= output.truncated;

    Ok(CheckResult {
        check_id,
        exit_code,
        duration: started.elapsed(),
        termination,
        local_output_truncated: output.truncated,
        provider_output,
    })
}

fn join_reader_workers(stdout_reader: ReaderWorker, stderr_reader: ReaderWorker) -> bool {
    let stdout_result = stdout_reader.join();
    let stderr_result = stderr_reader.join();
    stdout_result.is_err() || stderr_result.is_err()
}

fn terminate_and_reap(child: &mut crate::process::ManagedChild) -> Option<i32> {
    child.terminate_tree();
    child.wait().ok().and_then(|status| status.code())
}

fn cancelled_result(check_id: CheckId) -> CheckResult {
    CheckResult {
        check_id,
        exit_code: None,
        duration: Duration::ZERO,
        termination: CheckTermination::Cancelled,
        local_output_truncated: false,
        provider_output: ProviderOutput {
            text: String::new(),
            truncated: false,
        },
    }
}

#[derive(Default)]
struct BoundedOutput {
    bytes: Vec<u8>,
    truncated: bool,
}

fn read_output(
    mut reader: impl Read + Send + 'static,
    output: Arc<Mutex<BoundedOutput>>,
    overflow: Arc<AtomicBool>,
) -> ReaderWorker {
    let state = Arc::new(ReaderState::default());
    let worker_state = state.clone();
    let join = thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            let count = match reader.read(&mut buffer) {
                Ok(0) => break,
                Err(_) => {
                    worker_state.failed.store(true, Ordering::Release);
                    break;
                }
                Ok(count) => count,
            };
            let mut state = output.lock().expect("bounded process output lock");
            let remaining = MAX_CHECK_LOCAL_OUTPUT_BYTES.saturating_sub(state.bytes.len());
            let kept = count.min(remaining);
            state.bytes.extend_from_slice(&buffer[..kept]);
            if kept != count {
                state.truncated = true;
                overflow.store(true, Ordering::Release);
                break;
            }
        }
        worker_state.done.store(true, Ordering::Release);
    });
    ReaderWorker { state, join }
}

#[derive(Default)]
struct ReaderState {
    done: AtomicBool,
    failed: AtomicBool,
}

struct ReaderWorker {
    state: Arc<ReaderState>,
    join: thread::JoinHandle<()>,
}

impl ReaderWorker {
    fn done(&self) -> bool {
        self.state.done.load(Ordering::Acquire)
    }

    fn failed(&self) -> bool {
        self.state.failed.load(Ordering::Acquire)
    }

    fn join(self) -> thread::Result<()> {
        self.join.join()
    }
}

/// Redact structural credentials and known secret values before bounding provider output.
pub fn redact_provider_output(output: &str) -> ProviderOutput {
    redact_provider_output_with_known_secrets(output, &[])
}

/// Redact structural secret forms and already-known sensitive values before projection.
pub fn redact_provider_output_with_known_secrets(
    output: &str,
    known_secrets: &[&str],
) -> ProviderOutput {
    let redacted = redact_sensitive_values(output, known_secrets);
    let truncated = redacted.len() > MAX_CHECK_PROVIDER_OUTPUT_BYTES;
    let end = truncate_utf8(&redacted, MAX_CHECK_PROVIDER_OUTPUT_BYTES);
    ProviderOutput {
        text: redacted[..end].to_owned(),
        truncated,
    }
}

fn redact_sensitive_values(input: &str, known_secrets: &[&str]) -> String {
    let mut value = input.to_owned();
    redact_private_key_blocks(&mut value);
    redact_standalone_credential_formats(&mut value);
    for secret in known_secrets {
        if !secret.is_empty() {
            value = value.replace(secret, "[REDACTED]");
        }
    }
    redact_url_userinfo(&mut value);
    redact_marked_values(&value).unwrap_or_else(|| "[REDACTED]".to_owned())
}

fn redact_marked_values(value: &str) -> Option<String> {
    const MARKERS: &[&str] = &[
        "authorization",
        "api_key",
        "api-key",
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
    ];
    const MAX_MARKER_CANDIDATES: usize = 4_096;

    let mut redacted = String::with_capacity(value.len());
    let mut copied_until = 0;
    let mut cursor = 0;
    let mut candidates = 0;
    while cursor < value.len() {
        let Some(marker) = MARKERS
            .iter()
            .copied()
            .find(|marker| marker_matches_at(value, cursor, marker))
        else {
            cursor += 1;
            continue;
        };

        candidates += 1;
        if candidates > MAX_MARKER_CANDIDATES {
            return None;
        }
        let marker_end = cursor + marker.len();
        let Some((secret_start, secret_end)) = marked_secret_range(value, cursor, marker) else {
            cursor = marker_end;
            continue;
        };

        redacted.push_str(&value[copied_until..secret_start]);
        redacted.push_str("[REDACTED]");
        copied_until = secret_end;
        cursor = secret_end;
    }
    redacted.push_str(&value[copied_until..]);
    Some(redacted)
}

fn marker_matches_at(value: &str, start: usize, marker: &str) -> bool {
    value
        .as_bytes()
        .get(start..start + marker.len())
        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(marker.as_bytes()))
}

fn marked_secret_range(value: &str, marker_start: usize, marker: &str) -> Option<(usize, usize)> {
    let mut start = marker_start + marker.len();
    start += value[start..]
        .chars()
        .take_while(|character| character.is_ascii_whitespace() || matches!(character, '\'' | '\"'))
        .map(char::len_utf8)
        .sum::<usize>();
    let cli_value = marker_start >= 2 && value[..marker_start].ends_with("--");
    if value
        .as_bytes()
        .get(start)
        .is_some_and(|byte| matches!(byte, b':' | b'='))
    {
        start += 1;
        start += value[start..]
            .chars()
            .take_while(|character| character.is_ascii_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
    } else if marker == "authorization" || cli_value {
        // Authorization headers may use `Authorization Bearer <value>`.
    } else {
        return None;
    }

    if marker == "authorization" {
        return authorization_secret_range(value, start);
    }
    if marker_matches_at(value, start, "bearer ") {
        start += "bearer ".len();
    }
    let quoted = value
        .as_bytes()
        .get(start)
        .is_some_and(|byte| matches!(byte, b'\'' | b'\"'));
    if quoted {
        start += 1;
    }
    let end = value[start..]
        .char_indices()
        .find_map(|(index, character)| {
            (if quoted {
                matches!(character, '\'' | '\"')
            } else {
                character.is_ascii_whitespace() || matches!(character, ',' | ';' | '&')
            })
            .then_some(start + index)
        })
        .unwrap_or(value.len());
    (end > start).then_some((start, end))
}

fn authorization_secret_range(value: &str, start: usize) -> Option<(usize, usize)> {
    let quoted = value
        .as_bytes()
        .get(start)
        .copied()
        .filter(|byte| matches!(byte, b'\'' | b'\"'));
    let scheme_start = start + usize::from(quoted.is_some());
    let scheme_end = value[scheme_start..]
        .char_indices()
        .find_map(|(index, character)| {
            (character.is_ascii_whitespace() || matches!(character, '\'' | '\"' | '\r' | '\n'))
                .then_some(scheme_start + index)
        })
        .unwrap_or(value.len());
    let credential_start = scheme_end
        + value[scheme_end..]
            .chars()
            .take_while(|character| {
                character.is_ascii_whitespace() && !matches!(character, '\r' | '\n')
            })
            .map(char::len_utf8)
            .sum::<usize>();
    let value_end = value[credential_start..]
        .char_indices()
        .find_map(|(index, character)| {
            (matches!(character, '\r' | '\n')
                || quoted.is_some_and(|quote| character == char::from(quote)))
            .then_some(credential_start + index)
        })
        .unwrap_or(value.len());
    if credential_start < value_end {
        Some((credential_start, value_end))
    } else {
        (scheme_start < scheme_end).then_some((scheme_start, scheme_end))
    }
}

fn redact_private_key_blocks(value: &mut String) {
    const BEGIN_PREFIX: &str = "-----BEGIN ";
    const PRIVATE_KEY_LABELS: &[&str] = &[
        "PRIVATE KEY",
        "RSA PRIVATE KEY",
        "EC PRIVATE KEY",
        "OPENSSH PRIVATE KEY",
        "DSA PRIVATE KEY",
        "ENCRYPTED PRIVATE KEY",
    ];

    let mut from = 0;
    while let Some(relative_start) = value[from..].find(BEGIN_PREFIX) {
        let block_start = from + relative_start;
        let label_start = block_start + BEGIN_PREFIX.len();
        let Some(relative_label_end) = value[label_start..].find("-----") else {
            break;
        };
        let label_end = label_start + relative_label_end;
        let label = &value[label_start..label_end];
        if label.contains(['\r', '\n']) || !PRIVATE_KEY_LABELS.contains(&label) {
            from = label_start;
            continue;
        }

        let end_marker = format!("-----END {label}-----");
        let content_start = label_end + "-----".len();
        let block_end = value[content_start..]
            .find(&end_marker)
            .map(|index| content_start + index + end_marker.len())
            .unwrap_or(value.len());
        value.replace_range(block_start..block_end, "[REDACTED]");
        from = block_start + "[REDACTED]".len();
    }
}

fn redact_standalone_credential_formats(value: &mut String) {
    redact_github_tokens(value);
    redact_aws_access_keys(value);
}

fn redact_github_tokens(value: &mut String) {
    const PREFIXES: &[&str] = &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    let mut from = 0;
    while from < value.len() {
        let Some((token_start, prefix)) = PREFIXES
            .iter()
            .filter_map(|prefix| {
                value[from..]
                    .find(prefix)
                    .map(|index| (from + index, *prefix))
            })
            .min_by_key(|(index, _)| *index)
        else {
            break;
        };
        let body_start = token_start + prefix.len();
        let body_len = value[body_start..]
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric())
            .count();
        let token_end = body_start + body_len;
        if body_len >= 30
            && is_word_boundary_before(value, token_start)
            && is_word_boundary_after(value, token_end)
        {
            value.replace_range(token_start..token_end, "[REDACTED]");
            from = token_start + "[REDACTED]".len();
        } else {
            from = body_start;
        }
    }
}

fn redact_aws_access_keys(value: &mut String) {
    const PREFIX: &str = "AKIA";
    const BODY_LEN: usize = 16;
    let mut from = 0;
    while let Some(relative_start) = value[from..].find(PREFIX) {
        let token_start = from + relative_start;
        let token_end = token_start + PREFIX.len() + BODY_LEN;
        let valid_body = value
            .get(token_start + PREFIX.len()..token_end)
            .is_some_and(|body| {
                body.bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            });
        if valid_body
            && is_word_boundary_before(value, token_start)
            && is_word_boundary_after(value, token_end)
        {
            value.replace_range(token_start..token_end, "[REDACTED]");
            from = token_start + "[REDACTED]".len();
        } else {
            from = token_start + PREFIX.len();
        }
    }
}

fn is_word_boundary_before(value: &str, index: usize) -> bool {
    value[..index]
        .chars()
        .next_back()
        .is_none_or(|character| !character.is_ascii_alphanumeric() && character != '_')
}

fn is_word_boundary_after(value: &str, index: usize) -> bool {
    value[index..]
        .chars()
        .next()
        .is_none_or(|character| !character.is_ascii_alphanumeric() && character != '_')
}

fn redact_url_userinfo(value: &mut String) {
    let mut from = 0;
    while let Some(scheme) = value[from..].find("://") {
        let authority_start = from + scheme + 3;
        let authority_end = value[authority_start..]
            .find(['/', '?', '#', ' ', '\n', '\r'])
            .map(|index| authority_start + index)
            .unwrap_or(value.len());
        if let Some(at) = value[authority_start..authority_end].rfind('@') {
            let credentials_end = authority_start + at;
            if let Some(colon) = value[authority_start..credentials_end].find(':') {
                let secret_start = authority_start + colon + 1;
                value.replace_range(secret_start..credentials_end, "[REDACTED]");
                from = secret_start + "[REDACTED]".len();
                continue;
            }
        }
        from = authority_end;
    }
}

fn truncate_utf8(value: &str, limit: usize) -> usize {
    if value.len() <= limit {
        return value.len();
    }
    let mut end = limit;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    end
}

fn resolve_direct_program(program: &str) -> Result<PathBuf, AppError> {
    let path = std::env::var_os("PATH").ok_or_else(|| {
        AppError::new(
            "tool_check_unavailable",
            "The approved check executable is unavailable.",
        )
    })?;
    for directory in std::env::split_paths(&path) {
        for candidate in executable_candidates(&directory, program) {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(AppError::new(
        "tool_check_unavailable",
        "The approved check executable is unavailable.",
    ))
}

fn executable_candidates(directory: &Path, program: &str) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        vec![directory.join(format!("{program}.exe"))]
    }
    #[cfg(not(windows))]
    {
        vec![directory.join(program)]
    }
}

fn set_minimal_environment(command: &mut Command) {
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    #[cfg(windows)]
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn reader_worker_join_waits_for_stderr_after_stdout_panics() {
        let stdout_join = thread::spawn(|| panic!("forced stdout reader failure"));
        while !stdout_join.is_finished() {
            thread::yield_now();
        }
        let stdout_reader = ReaderWorker {
            state: Arc::new(ReaderState::default()),
            join: stdout_join,
        };

        let (release_stderr, wait_for_release) = mpsc::channel();
        let (stderr_finished, wait_for_stderr) = mpsc::channel();
        let stderr_reader = ReaderWorker {
            state: Arc::new(ReaderState::default()),
            join: thread::spawn(move || {
                wait_for_release.recv().unwrap();
                stderr_finished.send(()).unwrap();
            }),
        };

        let (join_result, wait_for_join) = mpsc::channel();
        let joiner = thread::spawn(move || {
            join_result
                .send(join_reader_workers(stdout_reader, stderr_reader))
                .unwrap();
        });

        let early_result = wait_for_join.recv_timeout(Duration::from_millis(100)).ok();
        release_stderr.send(()).unwrap();
        wait_for_stderr
            .recv_timeout(Duration::from_secs(1))
            .expect("stderr reader should finish after release");
        let join_failed = early_result.unwrap_or_else(|| {
            wait_for_join
                .recv_timeout(Duration::from_secs(1))
                .expect("reader joins should finish after stderr release")
        });
        joiner.join().unwrap();

        assert!(
            early_result.is_none(),
            "join returned before the stderr reader was released"
        );
        assert!(join_failed, "the stdout reader panic should be reported");
    }
}
