use game_studio_backend::mcp::{probe_mcp_with_cleanup, McpCleanupRuntime, McpProbeRequest};
use game_studio_backend::network::{validate_endpoint, EndpointKind};
use game_studio_backend::project::{register_project, validate_project_path_shape};
use game_studio_backend::provider::{probe_provider, ProbeStatus, ProviderProbeRequest};
use game_studio_backend::state::{
    add_idea_record, save_provider_record, IdeaBrief, IdeaInput, ProjectRecord, ProviderInput,
    ProviderPreset, Workspace, WorkspaceStore, SCHEMA_VERSION,
};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

#[test]
fn default_workspace_is_schema_one() {
    let directory = tempfile::tempdir().unwrap();
    let store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
    let snapshot = store.snapshot();

    assert_eq!(snapshot.schema_version, SCHEMA_VERSION);
    assert_eq!(snapshot.schema_version, 1);
    assert!(snapshot.providers.is_empty());
    assert!(snapshot.projects.is_empty());
    assert!(snapshot.ideas.is_empty());
}

fn probe_mcp(
    request: &McpProbeRequest,
    workspace: &Workspace,
) -> Result<game_studio_backend::provider::ProbeResult, game_studio_backend::state::AppError> {
    static CLEANUP: std::sync::OnceLock<McpCleanupRuntime> = std::sync::OnceLock::new();
    let runtime = CLEANUP.get_or_init(|| McpCleanupRuntime::new(64).unwrap());
    probe_mcp_with_cleanup(request, workspace, &runtime.handle())
}

#[test]
fn blocks_plain_http_off_machine() {
    assert!(validate_endpoint("http://192.0.2.1/v1").is_err());
}

#[test]
fn accepts_explicit_loopback_gateway() {
    let (_, kind) = validate_endpoint("http://127.0.0.1:20128/v1").unwrap();
    assert_eq!(kind, EndpointKind::LoopbackHttp);
}

#[test]
fn accepts_localhost_loopback_gateway() {
    let (_, kind) = validate_endpoint("http://localhost:51796/v1").unwrap();
    assert_eq!(kind, EndpointKind::LoopbackHttp);
}

#[test]
fn accepts_https_without_unsafe_url_components() {
    let (_, kind) = validate_endpoint("https://gateway.example/v1").unwrap();
    assert_eq!(kind, EndpointKind::Https);
}

#[test]
fn rejects_userinfo_query_fragment_and_unsupported_schemes() {
    for endpoint in [
        "https://user:secret@gateway.example/v1",
        "https://@gateway.example/v1",
        "https://gateway.example/v1?token=secret",
        "https://gateway.example/v1#frag",
        "file:///tmp/socket",
    ] {
        assert!(validate_endpoint(endpoint).is_err(), "accepted {endpoint}");
    }
}

#[test]
fn classifies_https_loopback_for_proxy_bypass() {
    let (_, kind) = validate_endpoint("https://127.0.0.1:20128/v1").unwrap();
    assert_eq!(kind, EndpointKind::LoopbackHttps);
}

#[test]
fn accepts_ipv6_loopback_and_classifies_proxy_bypass() {
    assert_eq!(
        validate_endpoint("http://[::1]:20128/v1").unwrap().1,
        EndpointKind::LoopbackHttp
    );
    assert_eq!(
        validate_endpoint("https://[::1]:20128/v1").unwrap().1,
        EndpointKind::LoopbackHttps
    );
}

#[test]
fn persists_only_non_secret_workspace_fields() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let mut store = WorkspaceStore::open(&path).unwrap();
    store
        .update(|workspace| {
            workspace.providers.push(ProviderPreset {
                id: "provider-1".into(),
                name: "Studio Gateway".into(),
                base_url: "https://gateway.example/v1".into(),
                model: "studio-coder".into(),
                protocol: "openai-compatible".into(),
                updated_at: "2026-09-08T00:00:00Z".into(),
            });
            Ok(())
        })
        .unwrap();

    let serialized = std::fs::read_to_string(path).unwrap();
    assert!(serialized.contains("Studio Gateway"));
    assert!(!serialized.to_ascii_lowercase().contains("credential"));
    assert!(!serialized.contains("session-secret"));
}

#[test]
fn corrupted_state_is_reported_without_being_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    std::fs::write(&path, b"{not-json").unwrap();
    let error = WorkspaceStore::open(&path).expect_err("corruption must fail");
    assert_eq!(error.code, "state_corrupt");
    assert_eq!(std::fs::read(&path).unwrap(), b"{not-json");
}

#[test]
fn unknown_secret_field_is_corruption_and_file_is_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let bytes = br#"{"schemaVersion":1,"providers":[{"id":"p","name":"n","baseUrl":"https://example.test/v1","model":"m","protocol":"openai-compatible","updatedAt":"now","credential":"secret"}],"projects":[],"ideas":[]}"#;
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        WorkspaceStore::open(&path).unwrap_err().code,
        "state_corrupt"
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn persisted_state_bounds_apply_on_load_and_before_write() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let oversized = serde_json::json!({"schemaVersion":1,"providers":[],"projects":[],"ideas":[{"id":"i","title":"x","description":"x".repeat(20_001),"createdAt":"now"}]});
    std::fs::write(&path, serde_json::to_vec(&oversized).unwrap()).unwrap();
    assert_eq!(
        WorkspaceStore::open(&path).unwrap_err().code,
        "state_bounds"
    );
    let fresh = directory.path().join("fresh.json");
    let mut store = WorkspaceStore::open(&fresh).unwrap();
    let error = store
        .update(|workspace| {
            for index in 0..1001 {
                workspace.ideas.push(IdeaBrief {
                    id: format!("i{index}"),
                    title: "t".into(),
                    description: "d".into(),
                    created_at: "now".into(),
                });
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.code, "state_bounds");
    assert!(store.snapshot().ideas.is_empty());
    assert!(!fresh.exists());
}

#[test]
fn oversized_state_file_is_rejected_before_deserialization() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(32 * 1024 * 1024 + 1).unwrap();

    assert_eq!(
        WorkspaceStore::open(&path).unwrap_err().code,
        "state_bounds"
    );
}

#[test]
fn reload_rejects_unsupported_schema_before_mutation() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let mut store = WorkspaceStore::open(&path).unwrap();
    let unsupported = br#"{"schemaVersion":2,"providers":[],"projects":[],"ideas":[]}"#;
    std::fs::write(&path, unsupported).unwrap();

    let error = store.update(|workspace| {
        workspace.ideas.push(IdeaBrief {
            id: "must-not-write".into(),
            title: "Blocked".into(),
            description: "Unsupported schema must stop this mutation.".into(),
            created_at: "2026-09-08T00:00:00Z".into(),
        });
        Ok(())
    });

    assert_eq!(error.unwrap_err().code, "state_version");
    assert!(store.snapshot().ideas.is_empty());
    assert_eq!(std::fs::read(path).unwrap(), unsupported);
}

#[test]
fn persisted_provider_semantics_and_unique_identity_are_enforced() {
    let directory = tempfile::tempdir().unwrap();
    let cases = [
        serde_json::json!({"schemaVersion":1,"providers":[{"id":"p1","name":"Gateway","baseUrl":"http://192.0.2.1/v1","model":"m","protocol":"openai-compatible","updatedAt":"now"}],"projects":[],"ideas":[]}),
        serde_json::json!({"schemaVersion":1,"providers":[{"id":"p1","name":"Gateway","baseUrl":"https://example.test/v1","model":"m","protocol":"other","updatedAt":"now"}],"projects":[],"ideas":[]}),
        serde_json::json!({"schemaVersion":1,"providers":[{"id":"p1","name":"Gateway","baseUrl":"https://example.test/v1","model":"m","protocol":"openai-compatible","updatedAt":"now"},{"id":"p2","name":"gateway","baseUrl":"https://example.test/v1","model":"m","protocol":"openai-compatible","updatedAt":"now"}],"projects":[],"ideas":[]}),
        serde_json::json!({"schemaVersion":1,"providers":[{"id":"shared","name":"Gateway","baseUrl":"https://example.test/v1","model":"m","protocol":"openai-compatible","updatedAt":"now"}],"projects":[],"ideas":[{"id":"shared","title":"Idea","description":"Description","createdAt":"now"}]}),
    ];
    for (index, workspace) in cases.into_iter().enumerate() {
        let path = directory.path().join(format!("provider-{index}.json"));
        std::fs::write(&path, serde_json::to_vec(&workspace).unwrap()).unwrap();
        assert_eq!(
            WorkspaceStore::open(path).unwrap_err().code,
            "state_invalid",
            "accepted invalid provider case {index}"
        );
    }
}

#[cfg(windows)]
#[test]
fn persisted_project_paths_require_canonical_unique_local_identity() {
    let directory = tempfile::tempdir().unwrap();
    let relative = serde_json::json!({"schemaVersion":1,"providers":[],"projects":[{"id":"p1","name":"Arena","canonicalPath":"relative\\Arena","unityVersion":"6000.3.10f1","registeredAt":"now"}],"ideas":[]});
    let duplicate = serde_json::json!({"schemaVersion":1,"providers":[],"projects":[{"id":"p1","name":"Arena","canonicalPath":"C:\\Games\\Arena","unityVersion":"6000.3.10f1","registeredAt":"now"},{"id":"p2","name":"Arena copy","canonicalPath":"\\\\?\\C:\\Games\\Arena\\","unityVersion":"6000.3.10f1","registeredAt":"now"}],"ideas":[]});
    for (name, workspace) in [("relative", relative), ("duplicate", duplicate)] {
        let path = directory.path().join(format!("{name}.json"));
        std::fs::write(&path, serde_json::to_vec(&workspace).unwrap()).unwrap();
        assert_eq!(
            WorkspaceStore::open(path).unwrap_err().code,
            "state_invalid",
            "accepted invalid project identity {name}"
        );
    }
}

#[test]
fn independent_stores_do_not_lose_updates() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let mut first = WorkspaceStore::open(&path).unwrap();
    let mut second = WorkspaceStore::open(&path).unwrap();
    first
        .update(|workspace| {
            workspace.ideas.push(IdeaBrief {
                id: "one".into(),
                title: "one".into(),
                description: "d".into(),
                created_at: "now".into(),
            });
            Ok(())
        })
        .unwrap();
    second
        .update(|workspace| {
            workspace.ideas.push(IdeaBrief {
                id: "two".into(),
                title: "two".into(),
                description: "d".into(),
                created_at: "now".into(),
            });
            Ok(())
        })
        .unwrap();
    assert_eq!(
        WorkspaceStore::open(&path).unwrap().snapshot().ideas.len(),
        2
    );
}

#[test]
fn state_permission_failure_preserves_in_memory_and_existing_data() {
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("not-a-directory");
    std::fs::write(&blocker, b"keep-me").unwrap();
    let mut store = WorkspaceStore::open(blocker.join("workspace.json")).unwrap();
    let error = store
        .update(|workspace| {
            workspace.ideas.push(IdeaBrief {
                id: "idea-1".into(),
                title: "Title".into(),
                description: "Description".into(),
                created_at: "2026-09-08T00:00:00Z".into(),
            });
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.code, "state_permission");
    assert!(store.snapshot().ideas.is_empty());
    assert_eq!(std::fs::read(blocker).unwrap(), b"keep-me");
}

#[test]
fn serialized_writer_preserves_concurrent_updates() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let store = Arc::new(Mutex::new(WorkspaceStore::open(&path).unwrap()));
    let mut workers = vec![];
    for index in 0..8 {
        let store = Arc::clone(&store);
        workers.push(std::thread::spawn(move || {
            store
                .lock()
                .unwrap()
                .update(|workspace| {
                    workspace.ideas.push(IdeaBrief {
                        id: format!("idea-{index}"),
                        title: format!("Idea {index}"),
                        description: "bounded brief".into(),
                        created_at: "2026-09-08T00:00:00Z".into(),
                    });
                    Ok(())
                })
                .unwrap();
        }));
    }
    for worker in workers {
        worker.join().unwrap();
    }

    let reopened = WorkspaceStore::open(&path).unwrap();
    assert_eq!(reopened.snapshot().ideas.len(), 8);
}

fn make_unity_project(root: &std::path::Path, version: &str) {
    std::fs::create_dir_all(root.join("Assets")).unwrap();
    std::fs::create_dir_all(root.join("ProjectSettings")).unwrap();
    std::fs::write(
        root.join("ProjectSettings/ProjectVersion.txt"),
        format!("m_EditorVersion: {version}\n"),
    )
    .unwrap();
}

#[test]
fn rejects_directory_without_unity_markers() {
    let directory = tempfile::tempdir().unwrap();
    let state_path = directory.path().join("state/workspace.json");
    let candidate = directory.path().join("NotUnity");
    std::fs::create_dir(&candidate).unwrap();
    let mut store = WorkspaceStore::open(state_path).unwrap();
    let error = register_project(&mut store, &candidate).unwrap_err();
    assert_eq!(error.code, "project_not_unity");
}

#[test]
fn registers_canonical_project_path_and_unity_version() {
    let directory = tempfile::tempdir().unwrap();
    let state_path = directory.path().join("state/workspace.json");
    let candidate = directory.path().join("Arena");
    make_unity_project(&candidate, "6000.3.10f1");
    let mut store = WorkspaceStore::open(state_path).unwrap();
    let record = register_project(&mut store, &candidate).unwrap();
    assert_eq!(record.name, "Arena");
    assert_eq!(record.unity_version, "6000.3.10f1");
    assert_eq!(
        record.canonical_path,
        std::fs::canonicalize(candidate).unwrap().to_string_lossy()
    );
}

#[cfg(windows)]
#[test]
fn registered_project_matches_mcp_identity_across_windows_path_forms() {
    let directory = tempfile::tempdir().unwrap();
    let candidate = directory.path().join("Arena");
    make_unity_project(&candidate, "6000.3.10f1");
    let mut store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
    let record = register_project(&mut store, &candidate).unwrap();
    let observed_path = record
        .canonical_path
        .strip_prefix(r"\\?\")
        .unwrap_or(&record.canonical_path)
        .replace('\\', "/");
    let initialize = format!(
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":"2025-03-26","serverInfo":{{"name":"fake-unity","version":"1"}},"_meta":{{"projectPath":"{observed_path}"}}}}}}"#
    );
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            &initialize,
            "Mcp-Session-Id: normalized-path\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://project/info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (endpoint, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint,
            project_id: Some(record.id),
        },
        &store.snapshot(),
    )
    .unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Connected);
    assert!(result.capabilities.contains(&"projectIdentity".to_string()));
    assert_eq!(
        result.observed_project_path.as_deref(),
        Some(observed_path.as_str())
    );
}

#[test]
fn rejects_duplicate_canonical_project_path() {
    let directory = tempfile::tempdir().unwrap();
    let state_path = directory.path().join("state/workspace.json");
    let candidate = directory.path().join("Arena");
    make_unity_project(&candidate, "6000.3.10f1");
    let mut store = WorkspaceStore::open(state_path).unwrap();
    register_project(&mut store, &candidate).unwrap();
    let error = register_project(&mut store, &candidate.join(".")).unwrap_err();
    assert_eq!(error.code, "project_duplicate");
    assert_eq!(store.snapshot().projects.len(), 1);
}

#[test]
fn rejects_network_or_relative_project_path_before_filesystem_access() {
    for path in [
        r"\\server\share\Unity",
        r"\\?\UNC\server\share\Unity",
        r"relative\Unity",
    ] {
        assert!(
            validate_project_path_shape(std::path::Path::new(path)).is_err(),
            "accepted {path}"
        );
    }
}

fn fake_http_server(
    responses: Vec<String>,
) -> (
    String,
    std::sync::mpsc::Receiver<String>,
    std::thread::JoinHandle<()>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = sender.send(read_http_request(&mut stream));
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (format!("http://{address}/v1"), receiver, handle)
}

fn fake_http_server_with_extra_probe(
    responses: Vec<String>,
) -> (
    String,
    std::sync::mpsc::Receiver<String>,
    std::sync::mpsc::Receiver<Option<String>>,
    std::thread::JoinHandle<()>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let (extra_sender, extra_receiver) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        for response in responses {
            let mut stream =
                accept_with_timeout(&listener, std::time::Duration::from_secs(2)).unwrap();
            sender.send(read_http_request(&mut stream)).unwrap();
            stream.write_all(response.as_bytes()).unwrap();
        }
        let extra = accept_with_timeout(&listener, std::time::Duration::from_millis(500))
            .ok()
            .map(|mut stream| read_http_request(&mut stream));
        extra_sender.send(extra).unwrap();
    });
    (
        format!("http://{address}/v1"),
        receiver,
        extra_receiver,
        handle,
    )
}

fn http_response(status: &str, content_type: &str, body: &str, extra: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}", body.len())
}

fn stalled_cleanup_server() -> (
    String,
    std::sync::mpsc::Receiver<()>,
    std::sync::mpsc::Sender<()>,
    std::sync::mpsc::Receiver<String>,
    std::thread::JoinHandle<()>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (request_tx, request_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let responses = [
            http_response(
                "200 OK",
                "application/json",
                r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
                "Mcp-Session-Id: stalled-session\r\n",
            ),
            http_response("202 Accepted", "application/json", "", ""),
            http_response(
                "200 OK",
                "application/json",
                r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
                "",
            ),
            http_response(
                "200 OK",
                "application/json",
                r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
                "",
            ),
        ];
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_http_request(&mut stream);
            request_tx.send(request).unwrap();
            stream.write_all(response.as_bytes()).unwrap();
        }
        let (mut cleanup, _) = listener.accept().unwrap();
        let request = read_http_request(&mut cleanup);
        request_tx.send(request).unwrap();
        started_tx.send(()).unwrap();
        release_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        cleanup
            .write_all(http_response("200 OK", "application/json", "", "").as_bytes())
            .unwrap();
    });
    (endpoint, started_rx, release_tx, request_rx, server)
}

fn read_http_request(stream: &mut std::net::TcpStream) -> String {
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                bytes.extend_from_slice(&buffer[..count]);
                if let Some(header_end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..header_end + 4]);
                    let length = headers
                        .lines()
                        .find_map(|line| {
                            line.split_once(':').and_then(|(name, value)| {
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                        })
                        .unwrap_or(0);
                    if bytes.len() >= header_end + 4 + length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn assert_safe_cleanup_request(request: &str, session_id: &str) {
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    assert_eq!(headers.lines().next(), Some("DELETE /v1 HTTP/1.1"));
    let lower = headers.to_ascii_lowercase();
    assert!(lower.contains("accept: application/json, text/event-stream"));
    assert!(lower.contains("mcp-protocol-version: 2025-03-26"));
    assert!(lower.contains(&format!("mcp-session-id: {session_id}")));
    assert!(!lower.contains("authorization:"));
    assert!(!lower.contains("cookie:"));
    assert!(!lower.contains("project"));
    assert!(!lower.contains("content-type:"));
    assert!(body.is_empty());
}

fn accept_with_timeout(
    listener: &std::net::TcpListener,
    timeout: std::time::Duration,
) -> Result<std::net::TcpStream, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Ok(stream),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() >= deadline {
                    return Err("timed out waiting for request".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn provider_request(base_url: String) -> ProviderProbeRequest {
    ProviderProbeRequest {
        base_url,
        model: "studio-coder".into(),
        credential: Some("session-secret".into()),
        generation_probe: true,
    }
}

#[test]
fn provider_rejects_invalid_credential_shape_before_network() {
    let request = ProviderProbeRequest {
        base_url: "http://127.0.0.1:9/v1".into(),
        model: "studio-coder".into(),
        credential: Some("bad\r\nheader".into()),
        generation_probe: true,
    };
    let error = probe_provider(&request).unwrap_err();
    assert_eq!(error.code, "credential_invalid");
}

#[test]
fn provider_reports_401_without_leaking_credential_or_url() {
    let (url, _, server) = fake_http_server(vec![http_response(
        "401 Unauthorized",
        "application/json",
        "{}",
        "",
    )]);
    let result = probe_provider(&provider_request(url.clone())).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.detail.contains("401"));
    assert!(!result.detail.contains("session-secret"));
    assert!(!result.detail.contains(&url));
}

#[test]
fn provider_does_not_claim_connected_when_configured_model_is_missing() {
    let body = r#"{"data":[{"id":"gpt-6-astra"}]}"#;
    let (url, _, server) =
        fake_http_server(vec![http_response("200 OK", "application/json", body, "")]);
    let result = probe_provider(&ProviderProbeRequest {
        base_url: url,
        model: "gpt-5.6-sol".into(),
        credential: Some("session-secret".into()),
        generation_probe: false,
    })
    .unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert!(result.detail.to_ascii_lowercase().contains("model"));
}

#[test]
fn provider_connection_failure_returns_safe_diagnostic() {
    let reserved = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let unavailable = reserved.local_addr().unwrap();
    drop(reserved);
    let result = probe_provider(&ProviderProbeRequest {
        base_url: format!("http://{unavailable}/v1"),
        model: "studio-coder".into(),
        credential: None,
        generation_probe: true,
    })
    .unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert_eq!(result.detail, "Provider connection could not be completed.");
}

#[test]
fn provider_refuses_redirects() {
    let (url, _, server) = fake_http_server(vec![http_response(
        "302 Found",
        "text/plain",
        "",
        "Location: https://other.example/v1\r\n",
    )]);
    let result = probe_provider(&provider_request(url)).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.detail.to_ascii_lowercase().contains("redirect"));
}

#[test]
fn provider_rejects_malformed_or_oversized_response() {
    let oversized = "x".repeat(262_145);
    for body in ["not-json".to_string(), oversized] {
        let (url, _, server) =
            fake_http_server(vec![http_response("200 OK", "application/json", &body, "")]);
        let result = probe_provider(&provider_request(url)).unwrap();
        server.join().unwrap();
        assert_eq!(result.status, ProbeStatus::Failed);
    }
}

#[test]
fn provider_marks_tool_call_capability_absent_as_limited() {
    let body = r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#;
    let (url, _, server) =
        fake_http_server(vec![http_response("200 OK", "application/json", body, "")]);
    let result = probe_provider(&provider_request(url)).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["chat"]);
}

#[test]
fn provider_rejects_malformed_message_as_chat_capability() {
    for message in [
        "null",
        "{}",
        r#""assistant""#,
        r#"{"role":"assistant"}"#,
        r#"{"role":"user","content":"ok"}"#,
        r#"{"role":"assistant","content":123}"#,
    ] {
        let body = format!(r#"{{"choices":[{{"message":{message}}}]}}"#);
        let (url, _, server) =
            fake_http_server(vec![http_response("200 OK", "application/json", &body, "")]);
        let result = probe_provider(&provider_request(url)).unwrap();
        server.join().unwrap();

        assert_eq!(result.status, ProbeStatus::Failed, "accepted {message}");
        assert!(result.capabilities.is_empty(), "accepted {message}");
    }
}

#[test]
fn provider_shapes_transient_authorization_and_observes_tool_calls() {
    let body = r#"{"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"call_1","type":"function","function":{"name":"foundation_probe","arguments":"{}"}}]}}]}"#;
    let (url, captured, server) =
        fake_http_server(vec![http_response("200 OK", "application/json", body, "")]);
    let result = probe_provider(&provider_request(url)).unwrap();
    let request = captured.recv().unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Connected);
    assert!(result.capabilities.contains(&"toolCalling".to_string()));
    assert!(request
        .to_ascii_lowercase()
        .contains("authorization: bearer session-secret"));
    assert!(request.contains("\"model\":\"studio-coder\""));
    assert!(request.contains("\"name\":\"foundation_probe\""));
}

#[test]
fn provider_rejects_null_tool_call_as_capability() {
    let body = r#"{"choices":[{"message":{"role":"assistant","tool_calls":[null]}}]}"#;
    let (url, _, server) =
        fake_http_server(vec![http_response("200 OK", "application/json", body, "")]);
    let result = probe_provider(&provider_request(url)).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.capabilities.is_empty());
}

#[test]
fn provider_requires_exact_probe_tool_call_shape() {
    let invalid_calls = [
        r#"{"id":"call_1","type":"function","function":{"name":"other_function","arguments":"{}"}}"#,
        r#"{"type":"function","function":{"name":"foundation_probe","arguments":"{}"}}"#,
        r#"{"id":"call_1","type":"function","function":{"name":"foundation_probe","arguments":"not-json"}}"#,
        r#"{"id":"call_1","type":"function","function":{"name":"foundation_probe","arguments":"[]"}}"#,
        r#"{"id":"call_1","type":"function","function":{"name":"foundation_probe","arguments":"{\"unexpected\":true}"}}"#,
    ];
    for call in invalid_calls {
        let body = format!(
            r#"{{"choices":[{{"message":{{"role":"assistant","tool_calls":[{call}]}}}}]}}"#
        );
        let (url, _, server) =
            fake_http_server(vec![http_response("200 OK", "application/json", &body, "")]);
        let result = probe_provider(&provider_request(url)).unwrap();
        server.join().unwrap();
        assert_eq!(result.status, ProbeStatus::Failed, "accepted {call}");
        assert!(result.capabilities.is_empty(), "accepted {call}");
    }
}

fn selected_workspace(path: &str) -> Workspace {
    Workspace {
        schema_version: 1,
        providers: vec![],
        ideas: vec![],
        projects: vec![ProjectRecord {
            id: "project-1".into(),
            name: "Arena".into(),
            canonical_path: path.into(),
            unity_version: "6000.3.10f1".into(),
            registered_at: "2026-09-08T00:00:00Z".into(),
        }],
    }
}

fn mcp_request(endpoint: String) -> McpProbeRequest {
    McpProbeRequest {
        endpoint,
        project_id: Some("project-1".into()),
    }
}

fn project_info_read_response(uri: &str, path: &str) -> String {
    let text = serde_json::json!({
        "success": true,
        "message": "Retrieved project info.",
        "error": null,
        "data": {
            "projectRoot": path,
            "projectName": "Arena",
            "unityVersion": "6000.3.10f1",
            "platform": "StandaloneWindows64",
            "assetsPath": format!("{path}/Assets")
        },
        "hint": null
    })
    .to_string();
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "result": {
            "contents": [{
                "uri": uri,
                "mimeType": "text/plain",
                "text": text
            }]
        }
    })
    .to_string()
}

#[test]
fn mcp_rejects_malformed_sse() {
    let response = http_response(
        "200 OK",
        "text/event-stream",
        "event: message\ndata: not-json\n\n",
        "",
    );
    let (url, _, server) = fake_http_server(vec![response]);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.detail.contains("SSE"));
}

#[test]
fn mcp_rejects_json_rpc_id_and_protocol_mismatch() {
    for body in [
        r#"{"jsonrpc":"2.0","id":99,"result":{"protocolVersion":"2025-03-26"}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"1999-01-01"}}"#,
    ] {
        let (url, _, server) =
            fake_http_server(vec![http_response("200 OK", "application/json", body, "")]);
        let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
        server.join().unwrap();
        assert_eq!(result.status, ProbeStatus::Failed);
    }
}

#[test]
fn mcp_marks_absent_tool_capability_as_limited() {
    let path = "C:\\Games\\Arena";
    let initialize = format!(
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":"2025-03-26","serverInfo":{{"name":"fake-unity","version":"1"}},"_meta":{{"projectPath":"{escaped}"}}}}}}"#,
        escaped = path.replace('\\', "\\\\")
    );
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            &initialize,
            "Mcp-Session-Id: test-session\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["projectIdentity"]);
}

#[test]
fn mcp_rejects_foreign_project_identity() {
    let initialize = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"},"_meta":{"projectPath":"C:\\Games\\Foreign"}}}"#;
    let (url, _, server) = fake_http_server(vec![http_response(
        "200 OK",
        "application/json",
        initialize,
        "",
    )]);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.detail.to_ascii_lowercase().contains("identity"));
}

#[test]
fn mcp_reads_recognized_project_info_to_bind_selected_project() {
    let path = "C:\\Games\\Arena";
    let project_info = project_info_read_response("mcpforunity://project/info", path);
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"project_info","mimeType":"text/plain"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();

    assert_eq!(result.status, ProbeStatus::Connected);
    assert_eq!(result.observed_project_path.as_deref(), Some(path));
    assert!(result.capabilities.contains(&"projectIdentity".to_string()));
    let requests: Vec<_> = (0..5)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    server.join().unwrap();
    assert!(requests[4].contains("\"method\":\"resources/read\""));
    assert!(requests[4].contains("\"uri\":\"mcpforunity://project/info\""));
}

#[test]
fn mcp_binds_pretty_printed_project_info_json() {
    let path = "C:\\Games\\Arena";
    let project_info = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "result": {
            "contents": [{
                "uri": "mcpforunity://project/info",
                "mimeType": "text/plain",
                "text": r#"{
  "success": true,
  "data": {
    "projectRoot": "C:\\Games\\Arena"
  }
}"#
            }]
        }
    })
    .to_string();
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"project_info"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Connected);
    assert_eq!(result.observed_project_path.as_deref(), Some(path));
    assert!(result.capabilities.contains(&"projectIdentity".to_string()));
}

#[test]
fn mcp_reads_legacy_project_info_uri_returned_by_v8_server() {
    let path = "C:\\Games\\Arena";
    let project_info = project_info_read_response("unity://project/info", path);
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"8.1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://project/info","name":"project_info","mimeType":"text/plain"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();

    assert_eq!(result.status, ProbeStatus::Connected);
    assert_eq!(result.observed_project_path.as_deref(), Some(path));
    let requests: Vec<_> = (0..5)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    server.join().unwrap();
    assert!(requests[4].contains("\"uri\":\"unity://project/info\""));
}

#[test]
fn mcp_rejects_foreign_identity_from_recognized_project_info() {
    let project_info =
        project_info_read_response("mcpforunity://project/info", "C:\\Games\\Foreign");
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"project_info"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();

    assert_eq!(result.status, ProbeStatus::Failed);
    assert!(result.detail.to_ascii_lowercase().contains("identity"));
    let requests: Vec<_> = (0..5)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    server.join().unwrap();
    assert!(requests[4].contains("\"method\":\"resources/read\""));
}

#[test]
fn mcp_does_not_bind_failed_project_info_payload() {
    let text = serde_json::json!({
        "success": false,
        "message": "No active Unity instance.",
        "error": "instance unavailable",
        "data": {"projectRoot": "C:\\Games\\Foreign"},
        "hint": null
    })
    .to_string();
    let project_info = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "result": {
            "contents": [{
                "uri": "mcpforunity://project/info",
                "mimeType": "text/plain",
                "text": text
            }]
        }
    })
    .to_string();
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"project_info"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    for _ in 0..5 {
        captured
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
    }
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.observed_project_path, None);
    assert!(!result.capabilities.contains(&"projectIdentity".to_string()));
}

#[test]
fn mcp_never_reads_unrecognized_resource_for_project_identity() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read_project","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/tags","name":"project_info"}]}}"#,
            "",
        ),
    ];
    let (url, captured, extra, server) = fake_http_server_with_extra_probe(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    let requests: Vec<_> = (0..4)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    let unexpected = extra
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert!(result.capabilities.contains(&"resources".to_string()));
    assert_eq!(requests.len(), 4);
    assert!(unexpected.is_none(), "read unrecognized resource");
}

#[test]
fn mcp_requires_exact_project_info_resource_name() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (url, captured, extra, server) = fake_http_server_with_extra_probe(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    for _ in 0..4 {
        captured
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
    }
    let unexpected = extra
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.observed_project_path, None);
    assert!(unexpected.is_none(), "read resource with non-exact name");
}

#[test]
fn mcp_requires_project_info_content_uri_to_match_request() {
    let path = "C:\\Games\\Arena";
    let project_info = project_info_read_response("unity://project/info", path);
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake-unity","version":"1"}}}"#,
            "",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"mcpforunity://project/info","name":"project_info"}]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", &project_info, ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();
    for _ in 0..5 {
        captured
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
    }
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.observed_project_path, None);
    assert!(!result.capabilities.contains(&"projectIdentity".to_string()));
}

#[test]
fn mcp_completes_streamable_http_handshake_and_observes_tools() {
    let path = "C:\\Games\\Arena";
    let initialize = format!(
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":"2025-03-26","serverInfo":{{"name":"fake-unity","version":"1"}},"_meta":{{"projectPath":"{escaped}"}}}}}}"#,
        escaped = path.replace('\\', "\\\\")
    );
    let responses = vec![
        http_response(
            "200 OK",
            "text/event-stream",
            &format!("event: message\ndata: {initialize}\n\n"),
            "Mcp-Session-Id: test-session\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"manage_scene","description":"read-only fixture","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://project/info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace(path)).unwrap();
    let requests: Vec<_> = (0..4).map(|_| captured.recv().unwrap()).collect();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Connected);
    assert!(result.capabilities.contains(&"resources".to_string()));
    assert_eq!(result.observed_project_path.as_deref(), Some(path));
    assert!(result.capabilities.contains(&"tools".to_string()));
    assert!(requests[0].contains("\"method\":\"initialize\""));
    assert!(requests[1]
        .to_ascii_lowercase()
        .contains("mcp-session-id: test-session"));
    assert!(requests[2].contains("\"method\":\"tools/list\""));
    assert!(requests[3].contains("\"method\":\"resources/list\""));
}

#[test]
fn mcp_releases_initialized_session_after_success() {
    let runtime = McpCleanupRuntime::new(1).unwrap();
    let cleanup = runtime.handle();
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
            "Mcp-Session-Id: cleanup-session\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
            "",
        ),
        http_response("200 OK", "application/json", "", ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp_with_cleanup(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
        &cleanup,
    )
    .unwrap();
    let requests: Vec<_> = (0..5)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert_safe_cleanup_request(&requests[4], "cleanup-session");
}

#[test]
fn mcp_releases_initialized_session_after_protocol_error() {
    let runtime = McpCleanupRuntime::new(1).unwrap();
    let cleanup = runtime.handle();
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"1999-01-01"}}"#,
            "Mcp-Session-Id: error-session\r\n",
        ),
        http_response("200 OK", "application/json", "", ""),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp_with_cleanup(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
        &cleanup,
    )
    .unwrap();
    let requests: Vec<_> = (0..2)
        .map(|_| {
            captured
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        })
        .collect();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Failed);
    assert_safe_cleanup_request(&requests[1], "error-session");
}

#[test]
fn mcp_stalled_cleanup_does_not_delay_probe_return() {
    let runtime = McpCleanupRuntime::new(1).unwrap();
    let cleanup = runtime.handle();
    let (endpoint, cleanup_started, release_cleanup, requests, server) = stalled_cleanup_server();
    let started = std::time::Instant::now();
    let result = probe_mcp_with_cleanup(
        &McpProbeRequest {
            endpoint,
            project_id: None,
        },
        &Workspace::default(),
        &cleanup,
    )
    .unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "probe waited for cleanup"
    );
    cleanup_started
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    for _ in 0..5 {
        requests
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
    }
    release_cleanup.send(()).unwrap();
    server.join().unwrap();
}

#[test]
fn mcp_cleanup_capacity_exhaustion_rejects_before_initialize() {
    let runtime = McpCleanupRuntime::new(1).unwrap();
    let cleanup = runtime.handle();
    let (endpoint, cleanup_started, release_cleanup, requests, server) = stalled_cleanup_server();
    probe_mcp_with_cleanup(
        &McpProbeRequest {
            endpoint,
            project_id: None,
        },
        &Workspace::default(),
        &cleanup,
    )
    .unwrap();
    cleanup_started
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();

    let guard = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    guard.set_nonblocking(true).unwrap();
    let guarded_endpoint = format!("http://{}/v1", guard.local_addr().unwrap());
    let error = probe_mcp_with_cleanup(
        &McpProbeRequest {
            endpoint: guarded_endpoint,
            project_id: None,
        },
        &Workspace::default(),
        &cleanup,
    )
    .unwrap_err();
    assert_eq!(error.code, "cleanup_busy");
    assert!(matches!(
        guard.accept(),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
    ));

    for _ in 0..5 {
        requests
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
    }
    release_cleanup.send(()).unwrap();
    server.join().unwrap();
}

#[test]
fn mcp_admitted_probe_drains_cleanup_during_runtime_teardown() {
    let runtime = McpCleanupRuntime::new(1).unwrap();
    let probe_cleanup = runtime.handle();
    let observer = runtime.handle();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let (initialize_seen_tx, initialize_seen_rx) = std::sync::mpsc::channel();
    let (release_initialize_tx, release_initialize_rx) = std::sync::mpsc::channel();
    let (server_result_tx, server_result_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let result = (|| -> Result<Vec<String>, String> {
            let mut requests = Vec::new();
            let mut initialize = accept_with_timeout(&listener, std::time::Duration::from_secs(2))?;
            requests.push(read_http_request(&mut initialize));
            initialize_seen_tx
                .send(())
                .map_err(|error| error.to_string())?;
            release_initialize_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|error| error.to_string())?;
            initialize
                .write_all(
                    http_response(
                        "200 OK",
                        "application/json",
                        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
                        "Mcp-Session-Id: teardown-session\r\n",
                    )
                    .as_bytes(),
                )
                .map_err(|error| error.to_string())?;
            for response in [
                http_response("202 Accepted", "application/json", "", ""),
                http_response(
                    "200 OK",
                    "application/json",
                    r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
                    "",
                ),
                http_response(
                    "200 OK",
                    "application/json",
                    r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
                    "",
                ),
                http_response("200 OK", "application/json", "", ""),
            ] {
                let mut stream = accept_with_timeout(&listener, std::time::Duration::from_secs(2))?;
                requests.push(read_http_request(&mut stream));
                stream
                    .write_all(response.as_bytes())
                    .map_err(|error| error.to_string())?;
            }
            Ok(requests)
        })();
        let _ = server_result_tx.send(result);
    });

    let probe_endpoint = endpoint.clone();
    let probe = std::thread::spawn(move || {
        probe_mcp_with_cleanup(
            &McpProbeRequest {
                endpoint: probe_endpoint,
                project_id: None,
            },
            &Workspace::default(),
            &probe_cleanup,
        )
    });
    initialize_seen_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();

    let (teardown_done_tx, teardown_done_rx) = std::sync::mpsc::channel();
    let teardown = std::thread::spawn(move || {
        drop(runtime);
        let _ = teardown_done_tx.send(());
    });
    let guarded = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    guarded.set_nonblocking(true).unwrap();
    let guarded_endpoint = format!("http://{}/v1", guarded.local_addr().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match probe_mcp_with_cleanup(
            &McpProbeRequest {
                endpoint: guarded_endpoint.clone(),
                project_id: None,
            },
            &Workspace::default(),
            &observer,
        ) {
            Err(error) if error.code == "cleanup_unavailable" => break,
            Err(error) if error.code == "cleanup_busy" && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            other => panic!("runtime did not enter teardown: {other:?}"),
        }
    }
    drop(observer);
    assert!(matches!(
        guarded.accept(),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
    ));
    release_initialize_tx.send(()).unwrap();

    let result = probe.join().unwrap().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    let requests = server_result_rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap()
        .unwrap();
    assert_eq!(requests.len(), 5);
    assert_safe_cleanup_request(&requests[4], "teardown-session");
    teardown_done_rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    teardown.join().unwrap();
    server.join().unwrap();
}

#[test]
fn mcp_resource_only_discovery_is_reported() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://project/info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (url, captured, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    let requests: Vec<_> = (0..4).map(|_| captured.recv().unwrap()).collect();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["resources"]);
    assert!(result.detail.contains("resources"));
    assert!(requests[3].contains("\"method\":\"resources/list\""));
}

#[test]
fn mcp_malformed_tool_schema_does_not_hide_valid_resources() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":"not-an-object"}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://project/info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["resources"]);
}

#[test]
fn mcp_empty_resources_without_selection_reports_truthfully() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["tools"]);
    assert!(result.detail.contains("resources"));
    assert!(!result
        .detail
        .to_ascii_lowercase()
        .contains("project identity"));
}

#[test]
fn mcp_rejects_null_tool_as_capability() {
    let initialize = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#;
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            initialize,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[null]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert!(!result.capabilities.contains(&"tools".to_string()));
}

#[test]
fn no_selected_project_does_not_claim_identity_observed() {
    let initialize = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#;
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            initialize,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://info","name":"Project info"}]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Connected);
    assert_eq!(result.observed_project_path, None);
    assert!(!result.capabilities.contains(&"projectIdentity".to_string()));
}

#[test]
fn selected_project_without_identity_reports_unbound_capabilities_truthfully() {
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(&mcp_request(url), &selected_workspace("C:\\Games\\Arena")).unwrap();
    server.join().unwrap();

    assert_eq!(result.status, ProbeStatus::Limited);
    assert_eq!(result.capabilities, vec!["tools"]);
    assert!(result.detail.contains("resources"));
    assert!(result.detail.contains("identity"));
}

#[test]
fn sse_parser_ignores_prior_event_and_stops_at_matching_id() {
    let stream = concat!(
        "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n",
        "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}\n\n",
        "data: not-json-after-match\n\n"
    );
    let mut reader = std::io::BufReader::new(stream.as_bytes());
    let value = game_studio_backend::mcp::parse_sse_stream(&mut reader, 2).unwrap();
    assert_eq!(value["id"], 2);
}

#[test]
fn mcp_malformed_resource_entry_is_not_a_capability() {
    let initialize = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"fake","version":"1"}}}"#;
    let responses = vec![
        http_response(
            "200 OK",
            "application/json",
            initialize,
            "Mcp-Session-Id: s\r\n",
        ),
        http_response("202 Accepted", "application/json", "", ""),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}"#,
            "",
        ),
        http_response(
            "200 OK",
            "application/json",
            r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[null]}}"#,
            "",
        ),
    ];
    let (url, _, server) = fake_http_server(responses);
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint: url,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Limited);
    assert!(!result.capabilities.contains(&"resources".to_string()));
}

#[test]
fn windows_project_identity_forms_compare_equally() {
    assert!(game_studio_backend::mcp::project_paths_equal(
        r"\\?\C:\Games\Arena",
        "C:/Games/Arena"
    ));
}

#[test]
fn project_reparse_attribute_is_rejected() {
    assert!(game_studio_backend::project::validate_windows_file_attributes(0x400).is_err());
    assert!(game_studio_backend::project::validate_windows_file_attributes(0).is_ok());
}

#[test]
fn project_reparse_fixture_is_rejected_when_host_can_create_it() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join("real");
    make_unity_project(&target, "6000.3.10f1");
    #[cfg(windows)]
    {
        let link = directory.path().join("linked");
        match std::os::windows::fs::symlink_dir(&target, &link) {
            Ok(()) => {
                let mut store =
                    WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
                assert_eq!(
                    register_project(&mut store, &link).unwrap_err().code,
                    "project_reparse_point"
                );
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::PermissionDenied
                    || error.raw_os_error() == Some(1314) =>
            {
                assert!(
                    game_studio_backend::project::validate_windows_file_attributes(0x400).is_err()
                );
            }
            Err(error) => panic!("unexpected symlink fixture failure: {error}"),
        }
    }
}

#[cfg(windows)]
#[test]
fn unity_marker_reparse_fixtures_are_rejected_when_host_can_create_them() {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let directory = tempfile::tempdir().unwrap();

    let assets_project = directory.path().join("assets-project");
    std::fs::create_dir_all(assets_project.join("ProjectSettings")).unwrap();
    std::fs::write(
        assets_project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1\n",
    )
    .unwrap();
    let real_assets = directory.path().join("real-assets");
    std::fs::create_dir(&real_assets).unwrap();
    let first_link = symlink_dir(&real_assets, assets_project.join("Assets"));
    if let Err(error) = first_link {
        if error.kind() == std::io::ErrorKind::PermissionDenied
            || error.raw_os_error() == Some(1314)
        {
            assert!(game_studio_backend::project::validate_windows_file_attributes(0x400).is_err());
            return;
        }
        panic!("unexpected marker symlink failure: {error}");
    }

    let settings_project = directory.path().join("settings-project");
    std::fs::create_dir_all(settings_project.join("Assets")).unwrap();
    let real_settings = directory.path().join("real-settings");
    std::fs::create_dir(&real_settings).unwrap();
    std::fs::write(
        real_settings.join("ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1\n",
    )
    .unwrap();
    symlink_dir(&real_settings, settings_project.join("ProjectSettings")).unwrap();

    let version_project = directory.path().join("version-project");
    std::fs::create_dir_all(version_project.join("Assets")).unwrap();
    std::fs::create_dir_all(version_project.join("ProjectSettings")).unwrap();
    let real_version = directory.path().join("real-version.txt");
    std::fs::write(&real_version, "m_EditorVersion: 6000.3.10f1\n").unwrap();
    symlink_file(
        &real_version,
        version_project.join("ProjectSettings/ProjectVersion.txt"),
    )
    .unwrap();

    for (index, project) in [assets_project, settings_project, version_project]
        .into_iter()
        .enumerate()
    {
        let mut store =
            WorkspaceStore::open(directory.path().join(format!("markers-{index}.json"))).unwrap();
        assert_eq!(
            register_project(&mut store, &project).unwrap_err().code,
            "project_reparse_point"
        );
    }
}

#[test]
fn oversized_project_version_marker_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let candidate = directory.path().join("Arena");
    make_unity_project(&candidate, &"x".repeat(16 * 1024 + 1));
    let mut store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();

    assert_eq!(
        register_project(&mut store, &candidate).unwrap_err().code,
        "project_marker_invalid"
    );
}

#[test]
fn writer_lock_contention_returns_typed_error() {
    use fs2::FileExt;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let mut store = WorkspaceStore::open(&path).unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("json.lock"))
        .unwrap();
    lock.lock_exclusive().unwrap();
    let error = store.update(|_| Ok(())).unwrap_err();
    assert_eq!(error.code, "state_lock");
}

#[test]
fn persistent_sse_returns_before_connection_eof() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let mut buffer = [0u8; 8192];
        let _ = first.read(&mut buffer).unwrap();
        first.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nMcp-Session-Id: s\r\nConnection: keep-alive\r\n\r\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-03-26\",\"serverInfo\":{\"name\":\"fake\",\"version\":\"1\"}}}\n\n").unwrap();
        first.flush().unwrap();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            drop(first);
        });
        for response in [
            http_response("202 Accepted", "application/json", "", ""),
            http_response(
                "200 OK",
                "application/json",
                r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}"#,
                "",
            ),
            http_response(
                "200 OK",
                "application/json",
                r#"{"jsonrpc":"2.0","id":3,"result":{"resources":[{"uri":"unity://info","name":"Project info"}]}}"#,
                "",
            ),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut buffer).unwrap();
            stream.write_all(response.as_bytes()).unwrap();
        }
        holder.join().unwrap();
    });
    let started = std::time::Instant::now();
    let result = probe_mcp(
        &McpProbeRequest {
            endpoint,
            project_id: None,
        },
        &Workspace::default(),
    )
    .unwrap();
    let elapsed = started.elapsed();
    server.join().unwrap();
    assert_eq!(result.status, ProbeStatus::Connected);
    assert!(
        elapsed < std::time::Duration::from_secs(1),
        "waited for EOF: {elapsed:?}"
    );
}

#[test]
fn saved_provider_validation_rejects_unsafe_endpoint() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
    let error = save_provider_record(
        &mut store,
        ProviderInput {
            name: "Unsafe".into(),
            base_url: "http://192.0.2.1/v1".into(),
            model: "model".into(),
            protocol: "openai-compatible".into(),
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "endpoint_invalid");
    assert!(store.snapshot().providers.is_empty());
}

#[test]
fn saved_provider_replaces_same_name_without_persisting_secret_field() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.json");
    let mut store = WorkspaceStore::open(&path).unwrap();
    for model in ["model-a", "model-b"] {
        save_provider_record(
            &mut store,
            ProviderInput {
                name: "Studio".into(),
                base_url: "https://gateway.example/v1".into(),
                model: model.into(),
                protocol: "openai-compatible".into(),
            },
        )
        .unwrap();
    }
    assert_eq!(store.snapshot().providers.len(), 1);
    assert_eq!(store.snapshot().providers[0].model, "model-b");
    assert!(!std::fs::read_to_string(path)
        .unwrap()
        .to_ascii_lowercase()
        .contains("credential"));
}

#[test]
fn idea_validation_rejects_blank_or_oversized_brief() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
    for input in [
        IdeaInput {
            title: "   ".into(),
            description: "description".into(),
        },
        IdeaInput {
            title: "title".into(),
            description: "x".repeat(20_001),
        },
    ] {
        assert_eq!(
            add_idea_record(&mut store, input).unwrap_err().code,
            "idea_invalid"
        );
    }
    assert!(store.snapshot().ideas.is_empty());
}

#[test]
fn idea_description_accepts_safe_multiline_text() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkspaceStore::open(directory.path().join("workspace.json")).unwrap();
    let idea = add_idea_record(
        &mut store,
        IdeaInput {
            title: "Multiline".into(),
            description: "Line one\nLine two\r\nLine three".into(),
        },
    )
    .expect("multiline descriptions should be accepted");
    assert_eq!(idea.description, "Line one\nLine two\r\nLine three");
}
