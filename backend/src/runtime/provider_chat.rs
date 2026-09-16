//! OpenAI-compatible chat adapter.  Credentials are deliberately request-only
//! and are never included in task events or serializable state.

use super::{EventSink, RuntimeHandle};
use crate::model::{TaskEvent, TaskEventKind};
use crate::network::{validate_endpoint, EndpointKind};
use crate::state::AppError;
use crate::tool_broker::{
    tool_schemas, CallDescriptor, ToolBudget, ToolCall, MAX_TOOL_ARGUMENT_BYTES,
};
use chrono::Utc;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MAX_MESSAGE_BYTES: usize = 256 * 1024;
const MAX_SSE_LINE_BYTES: usize = 256 * 1024;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOOL_RESULT_BYTES: usize = 512 * 1024;
const MAX_CALL_ID_BYTES: usize = 200;
const MAX_TOOL_NAME_BYTES: usize = 128;
const MAX_MESSAGES: usize = 100;
const MIN_TIMEOUT_MS: u64 = 250;
const MAX_TIMEOUT_MS: u64 = 120_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderChatMessage {
    pub role: String,
    pub content: String,
}

impl ProviderChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderChatRequest {
    pub task_id: String,
    pub session_id: String,
    pub endpoint: String,
    pub model: String,
    #[serde(skip_serializing)]
    pub credential: Option<String>,
    pub messages: Vec<ProviderChatMessage>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderToolInvocation {
    pub task_id: String,
    pub session_id: String,
    pub call_id: String,
    pub call: ToolCall,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderToolStatus {
    Success,
    Denied,
    Failed,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderToolResult {
    pub status: ProviderToolStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl ProviderToolResult {
    pub fn success(data: Value) -> Self {
        Self {
            status: ProviderToolStatus::Success,
            code: None,
            message: None,
            data: Some(data),
        }
    }

    pub fn denied(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status: ProviderToolStatus::Denied,
            code: Some(code.into()),
            message: Some(message.into()),
            data: None,
        }
    }

    pub fn failed(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status: ProviderToolStatus::Failed,
            code: Some(code.into()),
            message: Some(message.into()),
            data: None,
        }
    }
}

pub trait ProviderToolBroker: Send + Sync + 'static {
    fn invoke(&self, invocation: ProviderToolInvocation) -> ProviderToolResult;
}

#[derive(Default, Clone)]
pub struct ProviderChatAdapter {
    broker: Option<Arc<dyn ProviderToolBroker>>,
}

impl ProviderChatAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_broker(broker: Arc<dyn ProviderToolBroker>) -> Self {
        Self {
            broker: Some(broker),
        }
    }

    pub fn validate(&self, request: &ProviderChatRequest) -> Result<(), AppError> {
        validate_request(request)
    }

    /// Starts an OpenAI-compatible `/chat/completions` stream.  This is kept
    /// separate from `RuntimeAdapter` because a provider endpoint and session
    /// credential are intentionally not part of the persisted generic runtime request.
    pub fn start(
        &self,
        request: ProviderChatRequest,
        sink: EventSink,
    ) -> Result<RuntimeHandle, AppError> {
        validate_request(&request)?;
        let (base, endpoint_kind) = validate_endpoint(&request.endpoint)
            .map_err(|message| AppError::new("endpoint_invalid", message))?;
        // Preserve a configured base path such as `/v1`; Url::join would treat
        // a path without a trailing slash as a file and silently remove it.
        let endpoint = format!("{}/chat/completions", base.as_str().trim_end_matches('/'))
            .parse()
            .map_err(|_| AppError::new("endpoint_invalid", "Provider endpoint is invalid."))?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let thread_id = Arc::new(Mutex::new(None));
        let emitter = Emitter::new(&request, sink, cancelled.clone());
        emitter.emit(TaskEventKind::TaskStarted);
        let worker = emitter.clone();
        let broker = self.broker.clone();
        thread::spawn(move || run_stream(request, endpoint, endpoint_kind, worker, broker));
        Ok(RuntimeHandle::new(
            move || {
                emitter.cancel();
                Ok(())
            },
            thread_id,
        ))
    }

    /// Compatibility spelling retained for callers created before the public
    /// provider adapter contract was finalized.
    pub fn start_chat(
        &self,
        request: ProviderChatRequest,
        sink: EventSink,
    ) -> Result<RuntimeHandle, AppError> {
        self.start(request, sink)
    }
}

fn validate_request(request: &ProviderChatRequest) -> Result<(), AppError> {
    let valid = |value: &str, max: usize| {
        !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
    };
    if !valid(&request.task_id, 200)
        || !valid(&request.session_id, 200)
        || !valid(&request.model, 200)
        || request.messages.is_empty()
        || request.messages.len() > MAX_MESSAGES
        || !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&request.timeout_ms)
    {
        return Err(AppError::new(
            "provider_request",
            "Provider request is outside safety limits.",
        ));
    }
    validate_endpoint(&request.endpoint)
        .map_err(|message| AppError::new("endpoint_invalid", message))?;
    for message in &request.messages {
        if !matches!(message.role.as_str(), "system" | "user" | "assistant")
            || message.content.len() > MAX_MESSAGE_BYTES
            || contains_disallowed_text_control(&message.content)
        {
            return Err(AppError::new(
                "provider_request",
                "Provider message is outside safety limits.",
            ));
        }
    }
    if let Some(credential) = &request.credential {
        if credential.is_empty()
            || credential.len() > 8192
            || credential.chars().any(char::is_control)
        {
            return Err(AppError::new(
                "credential_invalid",
                "Credential format is invalid.",
            ));
        }
    }
    Ok(())
}

fn run_stream(
    request: ProviderChatRequest,
    endpoint: url::Url,
    kind: EndpointKind,
    emitter: Emitter,
    broker: Option<Arc<dyn ProviderToolBroker>>,
) {
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_millis(request.timeout_ms))
        .timeout(Duration::from_millis(request.timeout_ms));
    if matches!(
        kind,
        EndpointKind::LoopbackHttp | EndpointKind::LoopbackHttps
    ) {
        builder = builder.no_proxy();
    }
    let client = match builder.build() {
        Ok(value) => value,
        Err(_) => {
            emitter.fail(
                "client_unavailable",
                "Provider client could not be initialized.",
            );
            return;
        }
    };
    let mut messages = request
        .messages
        .iter()
        .map(|message| json!({"role": message.role, "content": message.content}))
        .collect::<Vec<_>>();
    let tools = tool_schemas()
        .iter()
        .map(|schema| {
            json!({
                "type": schema.kind,
                "function": {
                    "name": schema.function.name,
                    "description": schema.function.description,
                    "parameters": schema.function.parameters,
                }
            })
        })
        .collect::<Vec<_>>();
    let mut budget = ToolBudget::default();
    let mut response_bytes = 0usize;

    loop {
        if emitter.cancelled.load(Ordering::Acquire) {
            return;
        }
        let body = json!({
            "model": request.model,
            "messages": messages,
            "stream": true,
            "tools": tools,
            "tool_choice": "auto",
        });
        let mut call = client.post(endpoint.clone()).json(&body);
        if let Some(credential) = request.credential.as_deref() {
            call = call.bearer_auth(credential);
        }
        let response = match call.send() {
            Ok(value) => value,
            Err(error) => {
                emitter.fail(
                    if error.is_timeout() {
                        "provider_timeout"
                    } else {
                        "provider_unavailable"
                    },
                    if error.is_timeout() {
                        "Provider request timed out."
                    } else {
                        "Provider request could not be completed."
                    },
                );
                return;
            }
        };
        let status = response.status();
        if status.is_redirection() {
            emitter.fail("provider_redirect", "Provider redirect was refused.");
            return;
        }
        if matches!(
            status,
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
        ) {
            emitter.fail("provider_auth", "Provider rejected the credential.");
            return;
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            emitter.fail(
                "provider_model",
                "Provider endpoint or configured model was not found.",
            );
            return;
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            emitter.fail("provider_rate_limit", "Provider rate limit was reached.");
            return;
        }
        if matches!(
            status,
            reqwest::StatusCode::REQUEST_TIMEOUT | reqwest::StatusCode::GATEWAY_TIMEOUT
        ) {
            emitter.fail("provider_timeout", "Provider request timed out.");
            return;
        }
        if status.is_server_error() {
            emitter.fail(
                "provider_unavailable",
                &format!(
                    "Provider service is unavailable (HTTP {}).",
                    status.as_u16()
                ),
            );
            return;
        }
        if !status.is_success() {
            emitter.fail(
                "provider_response",
                &format!("Provider returned HTTP {}.", status.as_u16()),
            );
            return;
        }
        if response.content_length().is_some_and(|length| {
            response_bytes.saturating_add(length as usize) > MAX_RESPONSE_BYTES
        }) {
            emitter.fail(
                "response_bounds",
                "Provider response exceeded the safety limit.",
            );
            return;
        }
        let round = match consume_sse(response, &emitter, &mut response_bytes, broker.is_none()) {
            Ok(round) => round,
            Err(error) => {
                emitter.fail(&error.code, &error.message);
                return;
            }
        };
        if round.calls.is_empty() {
            emitter.complete();
            return;
        }
        let Some(broker) = broker.as_ref() else {
            emitter.emit(TaskEventKind::RuntimeWarning {
                code: "tool_execution_blocked".into(),
                message: "Provider tool execution is unavailable in this version.".into(),
            });
            emitter.complete();
            return;
        };
        let descriptors = round
            .calls
            .iter()
            .map(|call| CallDescriptor::new(call.index, call.id.clone()))
            .collect::<Vec<_>>();
        if let Err(error) = budget.begin_round(&descriptors) {
            emitter.fail(&error.code, &error.message);
            return;
        }
        let mut parsed = Vec::with_capacity(round.calls.len());
        for call in &round.calls {
            match ToolCall::parse(&call.name, &call.arguments) {
                Ok(value) => parsed.push(value),
                Err(error) => {
                    emitter.fail(&error.code, &error.message);
                    return;
                }
            }
        }
        messages.push(round.assistant_message());
        for (call, parsed_call) in round.calls.iter().zip(parsed) {
            if emitter.cancelled.load(Ordering::Acquire) {
                return;
            }
            if let Err(error) = budget.begin_call(&call.id) {
                emitter.fail(&error.code, &error.message);
                return;
            }
            let result = broker.invoke(ProviderToolInvocation {
                task_id: request.task_id.clone(),
                session_id: request.session_id.clone(),
                call_id: call.id.clone(),
                call: parsed_call,
            });
            if result.code.as_deref() == Some("task_cancelled") {
                emitter.cancel();
                return;
            }
            let content = bounded_tool_result(result);
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": content,
            }));
            if let Err(error) = budget.finish_call(&call.id) {
                emitter.fail(&error.code, &error.message);
                return;
            }
        }
        if let Err(error) = budget.finish_round() {
            emitter.fail(&error.code, &error.message);
            return;
        }
    }
}

fn bounded_tool_result(result: ProviderToolResult) -> String {
    let serialized = serde_json::to_string(&result).unwrap_or_else(|_| {
        r#"{"status":"failed","code":"tool_result_invalid","message":"The tool result could not be encoded."}"#.into()
    });
    if serialized.len() <= MAX_TOOL_RESULT_BYTES {
        serialized
    } else {
        r#"{"status":"failed","code":"tool_result_too_large","message":"The tool result exceeded the provider-visible limit."}"#.into()
    }
}

fn consume_sse(
    response: reqwest::blocking::Response,
    emitter: &Emitter,
    response_bytes: &mut usize,
    lenient_tools: bool,
) -> Result<ProviderRound, AppError> {
    let mut reader = BufReader::new(response);
    let mut done = false;
    let mut round = ProviderRound::default();
    loop {
        if emitter.cancelled.load(Ordering::Acquire) {
            return Err(AppError::new("task_cancelled", "The task was cancelled."));
        }
        let mut line = Vec::new();
        let bytes = match read_bounded_line(&mut reader, &mut line) {
            Ok(value) => value,
            Err(()) => {
                return Err(AppError::new(
                    "stream_bounds",
                    "Provider stream exceeded the safety limit.",
                ));
            }
        };
        if bytes == 0 {
            break;
        }
        *response_bytes = response_bytes.saturating_add(bytes);
        if *response_bytes > MAX_RESPONSE_BYTES {
            return Err(AppError::new(
                "stream_bounds",
                "Provider stream exceeded the safety limit.",
            ));
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            return Err(AppError::new(
                "stream_malformed",
                "Provider stream was malformed.",
            ));
        };
        let Some(data) = text.trim().strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            done = true;
            break;
        }
        let value: Value = match serde_json::from_str(data) {
            Ok(value) => value,
            Err(_) => {
                return Err(AppError::new(
                    "stream_malformed",
                    "Provider stream was malformed.",
                ));
            }
        };
        round.map_chunk(&value, emitter, lenient_tools)?;
    }
    if done {
        round.finish()
    } else {
        Err(AppError::new(
            "stream_malformed",
            "Provider stream ended without completion.",
        ))
    }
}

#[derive(Default)]
struct ProviderRound {
    content: String,
    accumulating: BTreeMap<usize, ToolCallFragments>,
    calls: Vec<CompleteToolCall>,
}

#[derive(Default)]
struct ToolCallFragments {
    id: String,
    name: String,
    arguments: String,
    kind_seen: bool,
}

struct CompleteToolCall {
    index: usize,
    id: String,
    name: String,
    arguments: String,
}

impl ProviderRound {
    fn map_chunk(
        &mut self,
        value: &Value,
        emitter: &Emitter,
        lenient_tools: bool,
    ) -> Result<(), AppError> {
        let choices = value
            .get("choices")
            .and_then(Value::as_array)
            .filter(|choices| choices.len() == 1)
            .ok_or_else(stream_malformed)?;
        let delta = choices[0]
            .get("delta")
            .and_then(Value::as_object)
            .ok_or_else(stream_malformed)?;
        if let Some(content) = delta.get("content") {
            if !content.is_null() {
                let text = content.as_str().ok_or_else(stream_malformed)?;
                if self.content.len().saturating_add(text.len()) > MAX_MESSAGE_BYTES
                    || contains_disallowed_text_control(text)
                {
                    return Err(stream_malformed());
                }
                if !text.is_empty() {
                    self.content.push_str(text);
                    emitter.emit(TaskEventKind::AssistantDelta { text: text.into() });
                }
            }
        }
        let Some(calls_value) = delta.get("tool_calls") else {
            return Ok(());
        };
        let calls = calls_value.as_array().ok_or_else(stream_malformed)?;
        if lenient_tools {
            emitter.emit(TaskEventKind::RuntimeWarning {
                code: "tool_execution_blocked".into(),
                message: "Provider tool execution is unavailable in this version.".into(),
            });
            return Ok(());
        }
        let mut indexes = HashSet::new();
        for fragment in calls {
            let fragment = fragment.as_object().ok_or_else(stream_malformed)?;
            let index = fragment
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|value| usize::try_from(value).ok())
                .ok_or_else(stream_malformed)?;
            if !indexes.insert(index) {
                return Err(AppError::new(
                    "tool_call_duplicate_index",
                    "Tool call indexes must be unique within a stream delta.",
                ));
            }
            if !self.accumulating.contains_key(&index)
                && self.accumulating.len() >= crate::tool_broker::MAX_TOOL_CALLS_PER_RESPONSE
            {
                return Err(AppError::new(
                    "tool_response_budget_exhausted",
                    "The provider response exceeded its tool-call budget.",
                ));
            }
            let call = self.accumulating.entry(index).or_default();
            if let Some(kind) = fragment.get("type") {
                if kind.as_str() != Some("function") || call.kind_seen {
                    return Err(stream_malformed());
                }
                call.kind_seen = true;
            }
            append_fragment(
                &mut call.id,
                fragment.get("id"),
                MAX_CALL_ID_BYTES,
                "tool_call_id_invalid",
            )?;
            if let Some(function) = fragment.get("function") {
                let function = function.as_object().ok_or_else(stream_malformed)?;
                append_fragment(
                    &mut call.name,
                    function.get("name"),
                    MAX_TOOL_NAME_BYTES,
                    "tool_name_invalid",
                )?;
                append_fragment(
                    &mut call.arguments,
                    function.get("arguments"),
                    MAX_TOOL_ARGUMENT_BYTES,
                    "tool_arguments_too_large",
                )?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Self, AppError> {
        let accumulating = std::mem::take(&mut self.accumulating);
        self.calls = accumulating
            .into_iter()
            .map(|(index, call)| {
                if call.id.is_empty() {
                    return Err(AppError::new(
                        "tool_call_missing_id",
                        "The provider tool call identifier is required.",
                    ));
                }
                if call.name.is_empty() {
                    return Err(AppError::new(
                        "tool_call_missing_name",
                        "The provider tool name is required.",
                    ));
                }
                if !call.kind_seen {
                    return Err(stream_malformed());
                }
                Ok(CompleteToolCall {
                    index,
                    id: call.id,
                    name: call.name,
                    arguments: call.arguments,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self)
    }

    fn assistant_message(&self) -> Value {
        let calls = self
            .calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": {"name": call.name, "arguments": call.arguments},
                })
            })
            .collect::<Vec<_>>();
        json!({"role": "assistant", "content": self.content, "tool_calls": calls})
    }
}

fn append_fragment(
    target: &mut String,
    value: Option<&Value>,
    limit: usize,
    code: &'static str,
) -> Result<(), AppError> {
    let Some(value) = value else {
        return Ok(());
    };
    let fragment = value.as_str().ok_or_else(stream_malformed)?;
    if contains_disallowed_text_control(fragment)
        || target.len().saturating_add(fragment.len()) > limit
    {
        return Err(AppError::new(code, "Provider tool-call data is invalid."));
    }
    target.push_str(fragment);
    Ok(())
}

fn stream_malformed() -> AppError {
    AppError::new("stream_malformed", "Provider stream was malformed.")
}

fn contains_disallowed_text_control(value: &str) -> bool {
    value
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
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
        if line.len().saturating_add(take) > MAX_SSE_LINE_BYTES {
            return Err(());
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if line.last() == Some(&b'\n') {
            return Ok(line.len());
        }
    }
}

#[derive(Clone)]
struct Emitter {
    task_id: String,
    session_id: String,
    sink: EventSink,
    cancelled: Arc<AtomicBool>,
    state: Arc<Mutex<EmitterState>>,
}

struct EmitterState {
    terminal: bool,
    sequence: u64,
    queue: VecDeque<TaskEvent>,
    draining: bool,
}

impl Emitter {
    fn new(request: &ProviderChatRequest, sink: EventSink, cancelled: Arc<AtomicBool>) -> Self {
        Self {
            task_id: request.task_id.clone(),
            session_id: request.session_id.clone(),
            sink,
            cancelled,
            state: Arc::new(Mutex::new(EmitterState {
                terminal: false,
                sequence: 0,
                queue: VecDeque::new(),
                draining: false,
            })),
        }
    }
    fn next(&self, sequence: u64, kind: TaskEventKind) -> TaskEvent {
        TaskEvent::new(
            &self.task_id,
            &self.session_id,
            sequence,
            Utc::now().to_rfc3339(),
            "openai-compatible",
            kind,
        )
    }
    fn emit(&self, kind: TaskEventKind) {
        if !self.cancelled.load(Ordering::Acquire) {
            self.enqueue(kind, false, false);
        }
    }
    fn finish(&self, kind: TaskEventKind) {
        self.enqueue(kind, true, false);
    }
    fn complete(&self) {
        self.finish(TaskEventKind::TaskCompleted)
    }
    fn fail(&self, code: &str, message: &str) {
        self.finish(TaskEventKind::TaskFailed {
            code: code.into(),
            message: message.into(),
        })
    }
    fn cancel(&self) {
        // Cancellation state and terminal admission share one mutex transition.
        // A worker cannot observe cancellation and then win a separate terminal
        // enqueue between these two decisions.
        self.enqueue(TaskEventKind::TaskCancelled, true, true)
    }
    fn enqueue(&self, kind: TaskEventKind, terminal: bool, cancellation: bool) {
        let begin_drain = {
            let mut state = self.state.lock().expect("provider emitter");
            if state.terminal || (!cancellation && self.cancelled.load(Ordering::Acquire)) {
                return;
            }
            if cancellation {
                self.cancelled.store(true, Ordering::Release);
            }
            if terminal {
                state.terminal = true;
            }
            state.sequence = state.sequence.saturating_add(1);
            let event = self.next(state.sequence, kind);
            state.queue.push_back(event);
            if state.draining {
                false
            } else {
                state.draining = true;
                true
            }
        };
        if begin_drain {
            self.drain();
        }
    }
    fn drain(&self) {
        loop {
            let event = {
                let mut state = self.state.lock().expect("provider emitter");
                match state.queue.pop_front() {
                    Some(event) => event,
                    None => {
                        state.draining = false;
                        return;
                    }
                }
            };
            // Sink callbacks run without the state lock. Reentrant emits append
            // to the FIFO queue and cannot overtake a queued cancellation.
            (self.sink)(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_marked_before_terminal_admission_rejects_worker_completion() {
        let request = ProviderChatRequest {
            task_id: "task".into(),
            session_id: "session".into(),
            endpoint: "http://127.0.0.1:1234/v1".into(),
            model: "test".into(),
            credential: None,
            messages: vec![ProviderChatMessage::user("hello")],
            timeout_ms: 1_000,
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let emitter = Emitter::new(
            &request,
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
            Arc::new(AtomicBool::new(false)),
        );

        // This is the precise old interleaving: RuntimeHandle marked the
        // cancellation atomic, then a worker admitted completion before the
        // separate TaskCancelled enqueue ran.
        emitter.cancelled.store(true, Ordering::Release);
        emitter.complete();
        emitter.cancel();

        assert!(matches!(
            events.lock().unwrap().last().unwrap().kind,
            TaskEventKind::TaskCancelled
        ));
    }
}
