use game_studio_backend::model::TaskEventKind;
use game_studio_backend::runtime::{
    CodexCliAdapter, RuntimeAdapter, RuntimeHandle, RuntimeRequest,
};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

fn adapter() -> CodexCliAdapter {
    CodexCliAdapter::fixture_for_tests()
}

fn request(mode: &str) -> RuntimeRequest {
    RuntimeRequest {
        task_id: "task-1".into(),
        session_id: "session-1".into(),
        project_root: std::env::current_dir().unwrap(),
        prompt: "safe prompt $not-expanded".into(),
        model: None,
        resume_thread_id: None,
        fork_thread_id: None,
        environment: [("FAKE_CODEX_MODE".into(), mode.into())]
            .into_iter()
            .collect(),
    }
}

#[test]
fn resume_uses_thread_argv_and_persists_metadata_before_later_events() {
    let temp = tempfile::tempdir().unwrap();
    let args_path = temp.path().join("resume-argv.txt");
    let mut req = request("normal");
    req.resume_thread_id = Some("thread-existing".into());
    req.environment
        .insert("FAKE_CODEX_ARGS".into(), args_path.display().to_string());
    let saved = Arc::new(Mutex::new(None));
    let saved_sink = saved.clone();
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let _handle = adapter()
        .with_thread_sink(Arc::new(move |id| {
            *saved_sink.lock().unwrap() = Some(id);
            Ok(())
        }))
        .start(
            req,
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    let args = std::fs::read_to_string(args_path).unwrap();
    let root = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    assert_eq!(args.trim(), format!("exec --json --color never --sandbox workspace-write --approve-for-me -C {} resume thread-existing -", root.display()));
    assert!(saved.lock().unwrap().is_some());
    assert!(!serde_json::to_string(&*events.lock().unwrap())
        .unwrap()
        .contains("thread_id"));
}

#[test]
fn fork_uses_thread_argv_and_persists_the_new_thread_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let args_path = temp.path().join("fork-argv.txt");
    let mut req = request("normal");
    req.fork_thread_id = Some("thread-source".into());
    req.environment
        .insert("FAKE_CODEX_ARGS".into(), args_path.display().to_string());
    let saved = Arc::new(Mutex::new(None));
    let saved_sink = saved.clone();
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let _handle = adapter()
        .with_thread_sink(Arc::new(move |id| {
            *saved_sink.lock().unwrap() = Some(id);
            Ok(())
        }))
        .start(
            req,
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    let args = std::fs::read_to_string(args_path).unwrap();
    let root = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    assert_eq!(args.trim(), format!("exec --json --color never --sandbox workspace-write --approve-for-me -C {} fork thread-source -", root.display()));
    assert!(saved.lock().unwrap().is_some());
}

#[test]
fn fork_and_resume_are_mutually_exclusive() {
    let mut req = request("normal");
    req.resume_thread_id = Some("thread-existing".into());
    req.fork_thread_id = Some("thread-source".into());

    let error = match adapter().start(req, Arc::new(|_| {})) {
        Ok(_) => panic!("resume and fork were accepted together"),
        Err(error) => error,
    };

    assert_eq!(error.code, "runtime_request");
}

#[test]
fn resume_rejects_option_shaped_and_unbounded_thread_ids_before_spawn() {
    for id in [
        "--last".to_owned(),
        "".into(),
        "../other".into(),
        "x".repeat(201),
    ] {
        let mut req = request("normal");
        req.resume_thread_id = Some(id);
        assert!(adapter().start(req, Arc::new(|_| {})).is_err());
    }
}

fn wait_for(events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if events.lock().unwrap().len() >= count {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "timed out waiting for {count} events; got {:?}",
        events.lock().unwrap()
    );
}

fn wait_terminal(events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if events.lock().unwrap().iter().any(|e| {
            matches!(
                e.kind,
                TaskEventKind::TaskCompleted
                    | TaskEventKind::TaskCancelled
                    | TaskEventKind::TaskFailed { .. }
            )
        }) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no terminal event: {:?}", events.lock().unwrap());
}

#[test]
fn failed_records_cannot_override_nonzero_process_exit() {
    for mode in ["failed-exit", "error-exit"] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let _handle = adapter()
            .start(
                request(mode),
                Arc::new(move |e| captured.lock().unwrap().push(e)),
            )
            .unwrap();
        wait_terminal(&events);
        assert!(
            matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == "runtime_exit")
        );
    }
}

#[test]
fn emits_two_deltas_command_result_and_redacted_diagnostics() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let _handle = adapter()
        .start(
            request("normal"),
            Arc::new(move |e| captured.lock().unwrap().push(e)),
        )
        .unwrap();
    wait_terminal(&events);
    let events = events.lock().unwrap();
    let deltas: Vec<_> = events
        .iter()
        .filter_map(|e| match &e.kind {
            TaskEventKind::AssistantDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, ["Hello", " world"]);
    assert!(events.iter().any(|e| matches!(&e.kind, TaskEventKind::CommandResult { command, exit_code: 3, artifact_path: Some(path), .. } if command == "git status" && path == "evidence/status.txt")));
    assert!(events.iter().any(|e| matches!(&e.kind, TaskEventKind::ToolFinished {label, status, ..} if label == "git status" && status == "completed")));
    assert!(events.iter().any(
        |e| matches!(&e.kind, TaskEventKind::RuntimeWarning {code, ..} if code == "stderr_redacted")
    ));
    assert!(!serde_json::to_string(&*events)
        .unwrap()
        .contains("private-secret"));
}

#[test]
fn parses_fixture_jsonl_into_normalized_events() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let adapter = adapter();
    let _handle = adapter
        .start(
            request("normal"),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    let events = events.lock().unwrap();
    assert!(matches!(events[0].kind, TaskEventKind::TaskStarted));
    assert!(events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "Hello")
    ));
    assert!(events.iter().any(|event| matches!(&event.kind, TaskEventKind::AssistantMessage { text } if text == "Hello world")));
    assert!(events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::ToolStarted { label, .. } if label == "git status")
    ));
    assert!(events.iter().any(|event| matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "unrecognized_output")));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCompleted
    ));
    assert!(events
        .windows(2)
        .all(|pair| pair[0].sequence < pair[1].sequence));
}

#[test]
fn projects_codex_file_changes_without_exposing_reasoning_as_warnings() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let _handle = adapter()
        .start(
            request("file-change"),
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);

    let events = events.lock().unwrap();
    let changes: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.kind {
            TaskEventKind::FileChangeObserved { path, kind } => {
                Some((path.as_str(), kind.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        changes,
        [
            ("src/reward.py", "modified"),
            ("tests/test_reward.py", "added")
        ]
    );
    assert!(!events.iter().any(|event| {
        matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "unrecognized_output")
    }));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCompleted
    ));
}

#[test]
fn uses_direct_cli_arguments_project_cwd_and_prompt_stdin() {
    let temp = tempfile::tempdir().unwrap();
    let args_path = temp.path().join("argv.txt");
    let capture_path = temp.path().join("stdin.txt");
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let adapter = adapter();
    let mut runtime_request = request("normal");
    runtime_request.project_root = temp.path().to_path_buf();
    runtime_request
        .environment
        .insert("FAKE_CODEX_ARGS".into(), args_path.display().to_string());
    runtime_request.environment.insert(
        "FAKE_CODEX_CAPTURE".into(),
        capture_path.display().to_string(),
    );
    let _handle = adapter
        .start(
            runtime_request.clone(),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    let args = std::fs::read_to_string(args_path).unwrap();
    let canonical_root = format!(r"\\?\{}", runtime_request.project_root.display());
    assert_eq!(
        args.split_whitespace().collect::<Vec<_>>(),
        vec![
            "exec",
            "--json",
            "--color",
            "never",
            "--sandbox",
            "workspace-write",
            "--approve-for-me",
            "-C",
            canonical_root.as_str(),
            "-",
        ]
    );
    let capture = std::fs::read_to_string(capture_path).unwrap();
    assert!(capture.starts_with(&runtime_request.project_root.display().to_string()));
    assert!(capture.contains("safe prompt $not-expanded"));
}

#[test]
fn rejects_oversize_output_and_does_not_complete() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let adapter = adapter();
    let _handle = adapter
        .start(
            request("oversize"),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    let events = events.lock().unwrap();
    assert!(events.iter().any(|event| matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "output_bounds")));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskFailed { .. }
    ));
}

#[test]
fn cancellation_is_idempotent_and_blocks_late_output() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let adapter = adapter();
    let handle = adapter
        .start(
            request("sleep"),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_for(&events, 2);
    handle.cancel().unwrap();
    handle.cancel().unwrap();
    wait_for(&events, 3);
    std::thread::sleep(Duration::from_millis(200));
    let events = events.lock().unwrap();
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
    assert!(!events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantMessage { text } if text == "late")
    ));
}

#[test]
fn total_output_bound_applies_without_waiting_for_a_newline() {
    for mode in ["oversize", "total-output"] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let _handle = adapter()
            .start(
                request(mode),
                Arc::new(move |event| captured.lock().unwrap().push(event)),
            )
            .unwrap();
        wait_terminal(&events);
        assert!(events.lock().unwrap().iter().any(|event| {
            matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "output_bounds")
        }));
    }
}

#[test]
fn joins_stderr_drain_before_emitting_redaction_warning() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let _handle = adapter()
        .start(
            request("stderr-late"),
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_terminal(&events);
    assert!(events.lock().unwrap().iter().any(|event| {
        matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "stderr_redacted")
    }));
}

#[test]
fn drop_cancels_and_rejects_late_output() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let handle = adapter()
        .start(
            request("sleep"),
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    wait_for(&events, 2);
    drop(handle);
    wait_terminal(&events);
    std::thread::sleep(Duration::from_millis(200));
    let events = events.lock().unwrap();
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
    assert!(!events.iter().any(|event| {
        matches!(&event.kind, TaskEventKind::AssistantMessage { text } if text == "late")
    }));
}

#[test]
fn blocked_callback_cannot_allow_cancellation_to_overtake_its_sequence() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let delivered = events.clone();
    let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let sink_gate = gate.clone();
    let handle = adapter()
        .start(
            request("normal"),
            Arc::new(move |event| {
                if matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "Hello")
                {
                    let (state, ready) = &*sink_gate;
                    let mut state = state.lock().unwrap();
                    state.0 = true;
                    ready.notify_all();
                    while !state.1 {
                        state = ready.wait(state).unwrap();
                    }
                }
                delivered.lock().unwrap().push(event);
            }),
        )
        .unwrap();
    let (state, ready) = &*gate;
    let mut state = state.lock().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.0 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let (next, timeout) = ready.wait_timeout(state, remaining).unwrap();
        state = next;
        if timeout.timed_out() {
            break;
        }
    }
    if !state.0 {
        drop(state);
        panic!(
            "assistant delta did not enter the callback; events: {:?}",
            events.lock().unwrap()
        );
    }
    drop(state);
    handle.cancel().unwrap();
    assert!(
        !events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event.kind, TaskEventKind::TaskCancelled)),
        "cancellation callback overtook the blocked assistant delta"
    );
    let mut state = gate.0.lock().unwrap();
    state.1 = true;
    gate.1.notify_all();
    drop(state);
    wait_terminal(&events);
    let events = events.lock().unwrap();
    assert!(events
        .windows(2)
        .all(|pair| pair[0].sequence < pair[1].sequence));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
}

#[test]
fn sink_can_cancel_reentrantly_without_deadlocking_delivery() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let delivered = events.clone();
    let handle_slot = Arc::new(Mutex::new(None::<RuntimeHandle>));
    let sink_handle = handle_slot.clone();
    let handle = adapter()
        .start(
            request("reentrant"),
            Arc::new(move |event| {
                if matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "Hello")
                {
                    sink_handle
                        .lock()
                        .unwrap()
                        .take()
                        .unwrap()
                        .cancel()
                        .unwrap();
                }
                delivered.lock().unwrap().push(event);
            }),
        )
        .unwrap();
    *handle_slot.lock().unwrap() = Some(handle);
    wait_terminal(&events);
    let events = events.lock().unwrap();
    assert!(events
        .windows(2)
        .all(|pair| pair[0].sequence < pair[1].sequence));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
}

#[cfg(windows)]
#[test]
fn cancellation_terminates_the_fixture_child_tree_before_returning() {
    let temp = tempfile::tempdir().unwrap();
    let ready = temp.path().join("tree-ready.txt");
    let marker = temp.path().join("tree-survived.txt");
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let mut runtime_request = request("sleep-tree");
    runtime_request
        .environment
        .insert("FAKE_CODEX_TREE_READY".into(), ready.display().to_string());
    runtime_request.environment.insert(
        "FAKE_CODEX_TREE_MARKER".into(),
        marker.display().to_string(),
    );
    let handle = adapter()
        .start(
            runtime_request,
            Arc::new(move |event| captured.lock().unwrap().push(event)),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready.exists(), "fixture did not spawn its child process");
    handle.cancel().unwrap();
    wait_terminal(&events);
    std::thread::sleep(Duration::from_millis(2300));
    assert!(
        !marker.exists(),
        "fixture child survived cancellation after TaskCancelled delivery"
    );
}
