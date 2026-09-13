//! Bounded runtime adapters. Adapters emit only normalized task events.

mod codex_cli;
mod provider_chat;

pub use codex_cli::CodexCliAdapter;
pub use provider_chat::{
    ProviderChatAdapter, ProviderChatMessage, ProviderChatRequest, ProviderToolBroker,
    ProviderToolInvocation, ProviderToolResult, ProviderToolStatus,
};

use crate::model::TaskEvent;
use crate::state::AppError;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    CodexCli,
    OpenAiCompatible,
    Hermes,
}

#[derive(Debug, Clone)]
pub struct RuntimeRequest {
    pub task_id: String,
    pub session_id: String,
    pub project_root: PathBuf,
    pub prompt: String,
    pub model: Option<String>,
    pub resume_thread_id: Option<String>,
    pub fork_thread_id: Option<String>,
    /// Test-only or caller-approved non-secret process environment additions.
    pub environment: BTreeMap<String, String>,
}

pub type EventSink = Arc<dyn Fn(TaskEvent) + Send + Sync + 'static>;
pub type ThreadSink = Arc<dyn Fn(String) -> Result<(), AppError> + Send + Sync + 'static>;

pub fn valid_thread_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// A runtime operation that can be stopped more than once without error.
pub struct RuntimeHandle {
    cancel: Arc<dyn Fn() -> Result<(), AppError> + Send + Sync + 'static>,
    thread_id: Arc<Mutex<Option<String>>>,
}

impl RuntimeHandle {
    pub(crate) fn new(
        cancel: impl Fn() -> Result<(), AppError> + Send + Sync + 'static,
        thread_id: Arc<Mutex<Option<String>>>,
    ) -> Self {
        Self {
            cancel: Arc::new(cancel),
            thread_id,
        }
    }

    pub fn cancel(&self) -> Result<(), AppError> {
        (self.cancel)()
    }
    /// Safe runtime metadata for later session persistence; never forwarded to the UI event stream.
    pub fn thread_id(&self) -> Option<String> {
        self.thread_id.lock().ok().and_then(|value| value.clone())
    }
}

impl Drop for RuntimeHandle {
    fn drop(&mut self) {
        let _ = self.cancel();
    }
}

pub trait RuntimeAdapter: Send + Sync {
    fn start(&self, request: RuntimeRequest, sink: EventSink) -> Result<RuntimeHandle, AppError>;
}
