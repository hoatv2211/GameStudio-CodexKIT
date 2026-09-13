use game_studio_backend::policy::WorkspacePolicy;
use game_studio_backend::tool_broker::{
    check_profile, redact_provider_output, run_project_check, CheckCancellation, CheckId,
    CheckTermination,
};
use std::time::Duration;

fn fixture_project(marker: Option<&str>) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    let tests = project.path().join("tests");
    std::fs::create_dir_all(&tests).unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tool-checks/test_fixture_check.py"),
        tests.join("test_fixture_check.py"),
    )
    .unwrap();
    if let Some(marker) = marker {
        std::fs::write(project.path().join(marker), "1").unwrap();
    }
    project
}

#[test]
fn closed_profiles_map_to_direct_fixed_argv() {
    let git = check_profile(CheckId::GitStatus);
    assert_eq!(git.program, "git");
    assert_eq!(git.args, ["status", "--short"]);
    assert!(!git.program.contains(['/', '\\']));
    assert!(git.args.iter().all(|arg| !arg.contains(['\n', '\r'])));

    let cargo = check_profile(CheckId::CargoTestWorkspace);
    assert_eq!(cargo.program, "cargo");
    assert_eq!(cargo.args, ["test", "--workspace", "--locked"]);

    let python = check_profile(CheckId::PythonUnittest);
    assert_eq!(python.program, "python");
    assert_eq!(
        python.args,
        [
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            "tests",
            "-p",
            "test_*.py"
        ]
    );
}

#[test]
fn provider_output_is_bounded_and_redacts_assignment_and_bearer_values() {
    let text = format!(
        "safe result\nAPI_KEY=private-value\nAuthorization: Bearer bearer-value\n{}",
        "x".repeat(70 * 1024)
    );
    let output = redact_provider_output(&text);
    assert!(output.truncated);
    assert!(output.text.len() <= 64 * 1024);
    assert!(output.text.contains("safe result"));
    assert!(!output.text.contains("private-value"));
    assert!(!output.text.contains("bearer-value"));
    assert!(output.text.contains("[REDACTED]"));
}

#[test]
fn provider_output_redacts_json_headers_cli_urls_and_known_secret_values() {
    let secret = "known-secret-value";
    let text = format!(
        "{{\"token\":\"json-secret\",\"api_key\":\"json-key\"}}\nAuthorization: Bearer header-secret\n--token cli-secret --api-key=cli-key\nhttps://user:url-pass@example.test/path?token=query-secret&password=query-password\n{secret}"
    );
    let output = game_studio_backend::tool_broker::redact_provider_output_with_known_secrets(
        &text,
        &[secret],
    );
    for leaked in [
        "json-secret",
        "json-key",
        "header-secret",
        "cli-secret",
        "cli-key",
        "url-pass",
        "query-secret",
        "query-password",
        secret,
    ] {
        assert!(
            !output.text.contains(leaked),
            "leaked {leaked}: {}",
            output.text
        );
    }
}

#[test]
fn provider_output_redacts_every_authorization_scheme_without_hiding_safe_text() {
    let text = "before Authorization: Basic basic-secret after\nAuthorization: ApiKey api-key-secret\nAuthorization: Digest digest-secret, realm=example\nAuthorization: Custom custom-secret\nafter";
    let output = redact_provider_output(text);
    for leaked in [
        "basic-secret",
        "api-key-secret",
        "digest-secret",
        "custom-secret",
    ] {
        assert!(
            !output.text.contains(leaked),
            "leaked {leaked}: {}",
            output.text
        );
    }
    assert!(output.text.contains("before"));
    assert!(output.text.contains("after"));
    assert!(output.text.contains("Authorization: Basic [REDACTED]"));
}

#[test]
fn provider_output_redacts_standalone_private_key_blocks() {
    let marker = "PRIVATE KEY";
    let text = format!(
        "before\n-----BEGIN {marker}-----\nfixture-private-material\n-----END {marker}-----\nafter"
    );
    let output = redact_provider_output(&text);

    assert!(output.text.contains("before"));
    assert!(output.text.contains("after"));
    assert!(!output.text.contains("fixture-private-material"));
    assert!(output.text.contains("[REDACTED]"));
}

#[test]
fn provider_output_redacts_standalone_known_credential_formats() {
    let github_token = format!("ghp_{}", "A".repeat(30));
    let aws_access_key = format!("AKIA{}", "B".repeat(16));
    let text = format!("before {github_token} middle {aws_access_key} after");
    let output = redact_provider_output(&text);

    assert!(output.text.contains("before"));
    assert!(output.text.contains("middle"));
    assert!(output.text.contains("after"));
    assert!(!output.text.contains(&github_token));
    assert!(!output.text.contains(&aws_access_key));
    assert_eq!(output.text.matches("[REDACTED]").count(), 2);
}

#[test]
fn dense_marker_input_exhausts_a_fixed_budget_and_fails_closed() {
    let sensitive_tail = "dense-marker-sensitive-tail";
    let text = format!("{}{}", "token ".repeat(10_000), sensitive_tail);

    let output = redact_provider_output(&text);

    assert_eq!(output.text, "[REDACTED]");
    assert!(!output.text.contains(sensitive_tail));
}

#[test]
fn cancelled_check_never_starts_a_profile() {
    let root =
        WorkspacePolicy::validate_root(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let cancellation = CheckCancellation::new();
    cancellation.cancel();

    let result = run_project_check(&root, CheckId::CargoTestWorkspace, &cancellation).unwrap();
    assert_eq!(result.termination, CheckTermination::Cancelled);
    assert!(result.exit_code.is_none());
    assert_eq!(result.duration, Duration::ZERO);
}

#[test]
fn python_profile_runs_at_revalidated_root_with_a_cleared_environment() {
    const CHILD_FLAG: &str = "GAME_STUDIO_TOOL_BROKER_ENV_CLEAR_TEST_CHILD";
    const TEST_NAME: &str = "python_profile_runs_at_revalidated_root_with_a_cleared_environment";
    if std::env::var_os(CHILD_FLAG).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([TEST_NAME, "--exact", "--nocapture"])
            .env(CHILD_FLAG, "1")
            .env("TOOL_BROKER_TEST_SECRET", "seeded-in-parent-process-only")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated child failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let project = fixture_project(None);
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let result =
        run_project_check(&root, CheckId::PythonUnittest, &CheckCancellation::new()).unwrap();

    assert_eq!(result.termination, CheckTermination::Completed);
    assert_eq!(result.exit_code, Some(0));
    assert!(result.provider_output.text.contains("fixture-safe"));
    assert!(!result.provider_output.text.contains("fixture-private"));
}

#[test]
fn local_output_cap_terminates_the_profile_tree() {
    let project = fixture_project(Some(".tool-check-output-limit"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let result =
        run_project_check(&root, CheckId::PythonUnittest, &CheckCancellation::new()).unwrap();

    assert_eq!(result.termination, CheckTermination::OutputLimit);
    assert!(result.local_output_truncated);
}

#[test]
fn local_output_truncation_survives_provider_redaction() {
    let project = fixture_project(Some(".tool-check-redacted-output-limit"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let result =
        run_project_check(&root, CheckId::PythonUnittest, &CheckCancellation::new()).unwrap();

    assert_eq!(result.termination, CheckTermination::OutputLimit);
    assert!(result.local_output_truncated);
    assert!(result.provider_output.truncated);
    assert!(result.provider_output.text.contains("[REDACTED]"));
}

#[test]
fn descendant_output_after_parent_exit_remains_bounded_and_contained() {
    let project = fixture_project(Some(".tool-check-parent-exits-output"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let result = game_studio_backend::tool_broker::run_project_check_with_timeout(
        &root,
        CheckId::PythonUnittest,
        &CheckCancellation::new(),
        Duration::from_secs(1),
    )
    .unwrap();

    assert!(matches!(
        result.termination,
        CheckTermination::Completed | CheckTermination::OutputLimit
    ));
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !project
            .path()
            .join(".tool-check-output-descendant-survived")
            .exists(),
        "output descendant escaped containment"
    );
}

#[test]
fn live_cancellation_terminates_the_running_profile() {
    let project = fixture_project(Some(".tool-check-cancel"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let cancellation = CheckCancellation::new();
    let worker_cancellation = cancellation.clone();
    let worker_root = root.clone();
    let worker = std::thread::spawn(move || {
        run_project_check(&worker_root, CheckId::PythonUnittest, &worker_cancellation).unwrap()
    });
    let ready = project.path().join(".tool-check-ready");
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while !ready.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ready.exists(), "fixture should start before cancellation");
    cancellation.cancel();

    assert_eq!(
        worker.join().unwrap().termination,
        CheckTermination::Cancelled
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        !project
            .path()
            .join(".tool-check-cancel-descendant-survived")
            .exists(),
        "cancellation leaked a descendant"
    );
}

#[test]
fn live_timeout_terminates_and_reaps_the_running_profile() {
    let project = fixture_project(Some(".tool-check-timeout"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let result = game_studio_backend::tool_broker::run_project_check_with_timeout(
        &root,
        CheckId::PythonUnittest,
        &CheckCancellation::new(),
        Duration::from_millis(100),
    )
    .unwrap();

    assert_eq!(result.termination, CheckTermination::TimedOut);
    assert!(result.duration < Duration::from_secs(2));
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        !project
            .path()
            .join(".tool-check-timeout-descendant-survived")
            .exists(),
        "timeout leaked a descendant"
    );
}

#[test]
fn closed_output_pipes_do_not_end_monitoring_before_live_timeout() {
    let project = fixture_project(Some(".tool-check-close-pipes"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let worker_root = root.clone();
    let worker = std::thread::spawn(move || {
        game_studio_backend::tool_broker::run_project_check_with_timeout(
            &worker_root,
            CheckId::PythonUnittest,
            &CheckCancellation::new(),
            Duration::from_secs(1),
        )
        .unwrap()
    });
    let ready = project.path().join(".tool-check-ready");
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !ready.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ready.exists(), "fixture did not close both output handles");
    let result = worker
        .join()
        .expect("runner must not panic after reader EOF");

    assert_eq!(result.termination, CheckTermination::TimedOut);
    assert!(result.duration < Duration::from_secs(2));
}

#[test]
fn parent_exit_with_inherited_pipes_is_contained_without_hanging_or_leaking() {
    let project = fixture_project(Some(".tool-check-parent-exits"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let started = std::time::Instant::now();
    let result = game_studio_backend::tool_broker::run_project_check_with_timeout(
        &root,
        CheckId::PythonUnittest,
        &CheckCancellation::new(),
        Duration::from_secs(1),
    )
    .unwrap();

    assert_eq!(result.termination, CheckTermination::Completed);
    assert!(started.elapsed() < Duration::from_secs(2));
    let marker = project.path().join(".tool-check-descendant-survived");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists(), "descendant escaped process containment");
}

#[cfg(debug_assertions)]
#[test]
fn monitor_error_terminates_and_reaps_the_descendant_tree_before_returning() {
    let project = fixture_project(Some(".tool-check-parent-exits"));
    let root = WorkspacePolicy::validate_root(project.path()).unwrap();
    let error = game_studio_backend::tool_broker::run_project_check_with_forced_monitor_error(
        &root,
        CheckId::PythonUnittest,
        &CheckCancellation::new(),
    )
    .unwrap_err();
    assert_eq!(error.code, "tool_check_wait");

    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !project
            .path()
            .join(".tool-check-descendant-survived")
            .exists(),
        "monitor-error cleanup leaked a descendant"
    );
}
