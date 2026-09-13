use crate::network::{validate_endpoint, EndpointKind};
use crate::provider::{ProbeResult, ProbeStatus};
use crate::state::{AppError, Workspace};
use serde::Deserialize;
use std::io::{BufRead, Read};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

const PROTOCOL_VERSION: &str = "2025-03-26";
const MAX_RESPONSE_BYTES: usize = 256 * 1024;
const UNITY_PROJECT_INFO_URI: &str = "mcpforunity://project/info";
const LEGACY_UNITY_PROJECT_INFO_URI: &str = "unity://project/info";

struct CleanupJob {
    endpoint: String,
    endpoint_kind: EndpointKind,
    session_id: String,
}

struct CleanupClients {
    external: reqwest::blocking::Client,
    loopback: reqwest::blocking::Client,
}

impl CleanupClients {
    fn build() -> Result<Self, AppError> {
        let base = || {
            reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(1))
                .timeout(Duration::from_secs(2))
        };
        let external = base().build().map_err(|_| cleanup_unavailable())?;
        let loopback = base()
            .no_proxy()
            .build()
            .map_err(|_| cleanup_unavailable())?;
        Ok(Self { external, loopback })
    }

    fn client(&self, endpoint_kind: EndpointKind) -> &reqwest::blocking::Client {
        match endpoint_kind {
            EndpointKind::LoopbackHttp | EndpointKind::LoopbackHttps => &self.loopback,
            EndpointKind::Https => &self.external,
        }
    }
}

struct CleanupShared {
    active: AtomicUsize,
    capacity: usize,
    available: AtomicBool,
}

#[derive(Clone)]
pub struct McpCleanupHandle {
    shared: Arc<CleanupShared>,
    sender: mpsc::SyncSender<CleanupJob>,
}

pub struct McpCleanupRuntime {
    shared: Arc<CleanupShared>,
    owner_sender: Option<mpsc::SyncSender<CleanupJob>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl McpCleanupRuntime {
    pub fn new(capacity: usize) -> Result<Self, AppError> {
        if capacity == 0 {
            return Err(cleanup_unavailable());
        }
        let clients = CleanupClients::build()?;
        let (sender, receiver) = mpsc::sync_channel(capacity);
        let shared = Arc::new(CleanupShared {
            active: AtomicUsize::new(0),
            capacity,
            available: AtomicBool::new(true),
        });
        let worker_shared = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("mcp-session-cleanup".into())
            .spawn(move || cleanup_worker(receiver, clients, worker_shared))
            .map_err(|_| cleanup_unavailable())?;
        Ok(Self {
            shared,
            owner_sender: Some(sender),
            worker: Some(worker),
        })
    }

    pub fn handle(&self) -> McpCleanupHandle {
        McpCleanupHandle {
            shared: Arc::clone(&self.shared),
            sender: self.owner_sender.as_ref().expect("runtime sender").clone(),
        }
    }
}

impl Drop for McpCleanupRuntime {
    fn drop(&mut self) {
        self.shared.available.store(false, Ordering::Release);
        self.owner_sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct SessionLease {
    shared: Arc<CleanupShared>,
    sender: mpsc::SyncSender<CleanupJob>,
    job: Option<CleanupJob>,
}

impl McpCleanupHandle {
    fn reserve(
        &self,
        endpoint: &str,
        endpoint_kind: EndpointKind,
    ) -> Result<SessionLease, AppError> {
        if !self.shared.available.load(Ordering::Acquire) {
            return Err(cleanup_unavailable());
        }
        self.shared
            .active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| {
                (active < self.shared.capacity).then_some(active + 1)
            })
            .map_err(|_| {
                AppError::new(
                    "cleanup_busy",
                    "MCP cleanup capacity is busy; retry after current diagnostics finish.",
                )
            })?;
        if !self.shared.available.load(Ordering::Acquire) {
            self.shared.active.fetch_sub(1, Ordering::AcqRel);
            return Err(cleanup_unavailable());
        }
        Ok(SessionLease {
            shared: Arc::clone(&self.shared),
            sender: self.sender.clone(),
            job: Some(CleanupJob {
                endpoint: endpoint.to_owned(),
                endpoint_kind,
                session_id: String::new(),
            }),
        })
    }
}

impl SessionLease {
    fn bind_session(&mut self, session_id: Option<String>) {
        if let Some(job) = &mut self.job {
            job.session_id = session_id.unwrap_or_default();
        }
    }
}

impl Drop for SessionLease {
    fn drop(&mut self) {
        let Some(job) = self.job.take() else {
            return;
        };
        if job.session_id.is_empty() {
            self.shared.active.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let sent = self.sender.try_send(job).is_ok();
        if !sent {
            self.shared.available.store(false, Ordering::Release);
            self.shared.active.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn cleanup_worker(
    receiver: mpsc::Receiver<CleanupJob>,
    clients: CleanupClients,
    shared: Arc<CleanupShared>,
) {
    while let Ok(job) = receiver.recv() {
        let _ = clients
            .client(job.endpoint_kind)
            .delete(job.endpoint)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL_VERSION)
            .header("Mcp-Session-Id", job.session_id)
            .send();
        shared.active.fetch_sub(1, Ordering::AcqRel);
    }
    shared.available.store(false, Ordering::Release);
}

fn cleanup_unavailable() -> AppError {
    AppError::new(
        "cleanup_unavailable",
        "MCP cleanup worker is unavailable; no session was initialized.",
    )
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProbeRequest {
    pub endpoint: String,
    pub project_id: Option<String>,
}

pub fn probe_mcp_with_cleanup(
    request: &McpProbeRequest,
    workspace: &Workspace,
    cleanup: &McpCleanupHandle,
) -> Result<ProbeResult, AppError> {
    let (_, endpoint_kind) = validate_endpoint(&request.endpoint)
        .map_err(|message| AppError::new("endpoint_invalid", message))?;
    let selected = match &request.project_id {
        Some(id) => Some(
            workspace
                .projects
                .iter()
                .find(|project| &project.id == id)
                .ok_or_else(|| {
                    AppError::new("project_unknown", "Selected project is not registered.")
                })?,
        ),
        None => None,
    };
    let mut builder = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8));
    if matches!(
        endpoint_kind,
        EndpointKind::LoopbackHttp | EndpointKind::LoopbackHttps
    ) {
        builder = builder.no_proxy();
    }
    let client = builder.build().map_err(|_| {
        AppError::new(
            "client_unavailable",
            "MCP diagnostic client could not be initialized.",
        )
    })?;
    let mut session_lease = cleanup.reserve(&request.endpoint, endpoint_kind)?;

    let initialize = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "game-studio-desktop", "version": env!("CARGO_PKG_VERSION")}
        }
    });
    let response = match client
        .post(&request.endpoint)
        .header("Accept", "application/json, text/event-stream")
        .json(&initialize)
        .send()
    {
        Ok(response) => response,
        Err(_) => return Ok(failed("MCP connection could not be completed.")),
    };
    let session_id = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    session_lease.bind_session(session_id.clone());
    let initialized = match parse_rpc_response(response, 1) {
        Ok(value) => value,
        Err(detail) => return Ok(failed(detail)),
    };
    let protocol = initialized
        .pointer("/result/protocolVersion")
        .and_then(serde_json::Value::as_str);
    if protocol != Some(PROTOCOL_VERSION) {
        return Ok(failed("MCP protocol version mismatch."));
    }
    let mut observed_project_path = initialized
        .pointer("/result/_meta/projectPath")
        .or_else(|| initialized.pointer("/result/projectPath"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    if let (Some(expected), Some(observed)) = (selected, observed_project_path.as_deref()) {
        if !project_paths_equal(&expected.canonical_path, observed) {
            return Ok(failed(
                "MCP project identity does not match the selected canonical project.",
            ));
        }
    }

    let notification =
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}});
    let mut notification_request = client
        .post(&request.endpoint)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .json(&notification);
    if let Some(session) = &session_id {
        notification_request = notification_request.header("Mcp-Session-Id", session);
    }
    let notification_response = match notification_request.send() {
        Ok(response) => response,
        Err(_) => return Ok(failed("MCP initialized notification failed.")),
    };
    if notification_response.status().is_redirection() {
        return Ok(failed("MCP redirect was refused."));
    }
    if !notification_response.status().is_success() {
        return Ok(failed(format!(
            "MCP initialized notification returned HTTP {}.",
            notification_response.status().as_u16()
        )));
    }

    let tools_request =
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
    let mut tools_outgoing = client
        .post(&request.endpoint)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .json(&tools_request);
    if let Some(session) = &session_id {
        tools_outgoing = tools_outgoing.header("Mcp-Session-Id", session);
    }
    let has_tools = tools_outgoing
        .send()
        .ok()
        .and_then(|response| parse_rpc_response(response, 2).ok())
        .and_then(|json| {
            json.pointer("/result/tools")
                .and_then(serde_json::Value::as_array)
                .cloned()
        })
        .is_some_and(|tools| tools.iter().any(valid_mcp_tool));
    let resources_request =
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list", "params": {}});
    let mut resources_outgoing = client
        .post(&request.endpoint)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .json(&resources_request);
    if let Some(session) = &session_id {
        resources_outgoing = resources_outgoing.header("Mcp-Session-Id", session);
    }
    let resources = resources_outgoing
        .send()
        .ok()
        .and_then(|response| parse_rpc_response(response, 3).ok())
        .and_then(|json| {
            json.pointer("/result/resources")
                .and_then(serde_json::Value::as_array)
                .cloned()
        })
        .unwrap_or_default();
    let has_resources = resources.iter().any(valid_mcp_resource);
    let project_info_uri = resources.iter().find_map(|resource| {
        if !valid_mcp_resource(resource) {
            return None;
        }
        let name = resource.get("name").and_then(serde_json::Value::as_str);
        let uri = resource.get("uri").and_then(serde_json::Value::as_str);
        (name == Some("project_info") && uri.is_some_and(is_project_info_uri))
            .then_some(uri.expect("checked above"))
    });
    let has_project_info = project_info_uri.is_some();
    if selected.is_some() && observed_project_path.is_none() && has_project_info {
        observed_project_path = read_project_info(
            &client,
            &request.endpoint,
            session_id.as_deref(),
            project_info_uri.expect("checked above"),
        );
    }
    if let (Some(expected), Some(observed)) = (selected, observed_project_path.as_deref()) {
        if !project_paths_equal(&expected.canonical_path, observed) {
            return Ok(failed(
                "MCP project identity does not match the selected canonical project.",
            ));
        }
    }
    let identity_observed = selected.is_some() && observed_project_path.is_some();
    let mut capabilities = Vec::new();
    if identity_observed {
        capabilities.push("projectIdentity".into());
    }
    if has_tools {
        capabilities.push("tools".into());
    }
    if has_resources {
        capabilities.push("resources".into());
    }
    Ok(ProbeResult {
        status: if has_tools && has_resources && (selected.is_none() || identity_observed) {
            ProbeStatus::Connected
        } else {
            ProbeStatus::Limited
        },
        detail: match (
            selected.is_some() && !identity_observed,
            has_tools,
            has_resources,
        ) {
            (true, true, true) => {
                "MCP tools and resources were observed, but selected-project identity was not exposed."
            }
            (true, true, false) => {
                "MCP tools were observed, but resources were unavailable and selected-project identity was not exposed."
            }
            (true, false, true) => {
                "MCP resources were observed, but tools were unavailable and selected-project identity was not exposed."
            }
            (true, false, false) => {
                "MCP handshake succeeded, but tools, resources, and selected-project identity were unavailable."
            }
            (false, true, true) if identity_observed => {
                "MCP handshake, selected-project identity, tools, and resources were observed."
            }
            (false, true, true) => "MCP handshake, tools, and resources were observed.",
            (false, true, false) => {
                "MCP handshake succeeded; tools were observed, but resources were unsupported, empty, or malformed."
            }
            (false, false, true) => {
                "MCP handshake succeeded; resources were observed, but tools were unsupported, empty, or malformed."
            }
            (false, false, false) => {
                "MCP handshake succeeded, but tools and resources were unsupported, empty, or malformed."
            }
        }
        .into(),
        capabilities,
        observed_project_path,
    })
}

fn read_project_info(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    session_id: Option<&str>,
    requested_uri: &str,
) -> Option<String> {
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "resources/read",
        "params": {"uri": requested_uri}
    });
    let mut outgoing = client
        .post(endpoint)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .json(&request);
    if let Some(session) = session_id {
        outgoing = outgoing.header("Mcp-Session-Id", session);
    }
    outgoing
        .send()
        .ok()
        .and_then(|response| parse_rpc_response(response, 4).ok())
        .and_then(|json| {
            json.pointer("/result/contents")
                .and_then(serde_json::Value::as_array)
                .and_then(|contents| {
                    contents
                        .iter()
                        .find_map(|content| project_root_from_content(content, requested_uri))
                })
        })
}

fn project_root_from_content(content: &serde_json::Value, requested_uri: &str) -> Option<String> {
    if content.get("uri").and_then(serde_json::Value::as_str) != Some(requested_uri) {
        return None;
    }
    let text = content.get("text").and_then(serde_json::Value::as_str)?;
    if text.is_empty() || text.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let project = serde_json::from_str::<serde_json::Value>(text).ok()?;
    if project.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    project
        .pointer("/data/projectRoot")
        .and_then(serde_json::Value::as_str)
        .filter(|path| {
            !path.is_empty() && path.len() <= 32_767 && !path.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

fn is_project_info_uri(uri: &str) -> bool {
    matches!(uri, UNITY_PROJECT_INFO_URI | LEGACY_UNITY_PROJECT_INFO_URI)
}

fn valid_mcp_tool(tool: &serde_json::Value) -> bool {
    tool.get("name")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|name| !name.is_empty() && name.len() <= 200)
        && tool
            .get("inputSchema")
            .and_then(serde_json::Value::as_object)
            .and_then(|schema| schema.get("type"))
            .and_then(serde_json::Value::as_str)
            == Some("object")
}

fn valid_mcp_resource(resource: &serde_json::Value) -> bool {
    resource
        .get("uri")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|uri| !uri.is_empty() && uri.len() <= 4096)
        && resource
            .get("name")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|name| !name.is_empty() && name.len() <= 200)
}

fn parse_rpc_response(
    response: reqwest::blocking::Response,
    expected_id: i64,
) -> Result<serde_json::Value, String> {
    if response.status().is_redirection() {
        return Err("MCP redirect was refused.".into());
    }
    if !response.status().is_success() {
        return Err(format!("MCP returned HTTP {}.", response.status().as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Err("MCP response exceeded the diagnostic size limit.".into());
    }
    let is_sse = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("text/event-stream"));
    if is_sse {
        return parse_sse_response(response, expected_id);
    }
    let mut body = Vec::new();
    response
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| "MCP response could not be read safely.".to_string())?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Err("MCP response exceeded the diagnostic size limit.".into());
    }
    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|_| "MCP response contained malformed JSON.".to_string())?;
    validate_rpc(json, expected_id)
}

fn parse_sse_response(
    response: reqwest::blocking::Response,
    expected_id: i64,
) -> Result<serde_json::Value, String> {
    let mut reader = std::io::BufReader::new(response.take((MAX_RESPONSE_BYTES + 1) as u64));
    parse_sse_stream(&mut reader, expected_id)
}

pub fn parse_sse_stream(
    reader: &mut impl BufRead,
    expected_id: i64,
) -> Result<serde_json::Value, String> {
    let mut line = String::new();
    let mut data = Vec::new();
    let mut total = 0usize;
    loop {
        line.clear();
        let count = reader
            .read_line(&mut line)
            .map_err(|_| "MCP SSE response could not be read safely.".to_string())?;
        if count == 0 {
            return Err("MCP SSE ended before the expected response event.".into());
        }
        total += count;
        if total > MAX_RESPONSE_BYTES {
            return Err("MCP response exceeded the diagnostic size limit.".into());
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if data.is_empty() {
                continue;
            }
            let payload = data.join("\n");
            data.clear();
            let json: serde_json::Value = serde_json::from_str(&payload)
                .map_err(|_| "MCP SSE response contained malformed JSON.".to_string())?;
            if json.get("id").and_then(serde_json::Value::as_i64) == Some(expected_id) {
                return validate_rpc(json, expected_id);
            }
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("data:") {
            data.push(value.trim_start().to_string());
        }
    }
}

fn validate_rpc(json: serde_json::Value, expected_id: i64) -> Result<serde_json::Value, String> {
    if json.get("jsonrpc").and_then(serde_json::Value::as_str) != Some("2.0")
        || json.get("id").and_then(serde_json::Value::as_i64) != Some(expected_id)
    {
        return Err("MCP JSON-RPC version or response ID mismatch.".into());
    }
    if json.get("error").is_some() {
        return Err("MCP returned a JSON-RPC error.".into());
    }
    Ok(json)
}

pub fn project_paths_equal(left: &str, right: &str) -> bool {
    normalize_project_path(left).eq_ignore_ascii_case(&normalize_project_path(right))
}

fn normalize_project_path(value: &str) -> String {
    let slashes = value.replace('/', "\\");
    slashes
        .strip_prefix("\\\\?\\")
        .unwrap_or(&slashes)
        .trim_end_matches('\\')
        .to_string()
}

fn failed(detail: impl Into<String>) -> ProbeResult {
    ProbeResult {
        status: ProbeStatus::Failed,
        detail: detail.into(),
        capabilities: vec![],
        observed_project_path: None,
    }
}
