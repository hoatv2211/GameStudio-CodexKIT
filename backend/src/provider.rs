use crate::network::{validate_endpoint, EndpointKind};
use crate::state::AppError;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProbeStatus {
    Connected,
    Limited,
    Failed,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub status: ProbeStatus,
    pub detail: String,
    pub capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_project_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProbeRequest {
    pub base_url: String,
    pub model: String,
    pub credential: Option<String>,
    #[serde(default)]
    pub generation_probe: bool,
}

pub fn probe_provider(request: &ProviderProbeRequest) -> Result<ProbeResult, AppError> {
    let (base_url, endpoint_kind) = validate_endpoint(&request.base_url)
        .map_err(|message| AppError::new("endpoint_invalid", message))?;
    if request.model.trim().is_empty()
        || request.model.len() > 200
        || request.model.chars().any(char::is_control)
    {
        return Err(AppError::new(
            "model_invalid",
            "Model ID is required and must not contain control characters.",
        ));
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
            "Provider diagnostic client could not be initialized.",
        )
    })?;
    let endpoint = format!(
        "{}/{}",
        base_url.as_str().trim_end_matches('/'),
        if request.generation_probe {
            "chat/completions"
        } else {
            "models"
        }
    );
    let mut outgoing = if request.generation_probe {
        client.post(endpoint).json(&serde_json::json!({
            "model": request.model,
            "messages": [{"role": "user", "content": "Call foundation_probe with an empty object."}],
            "tools": [{"type": "function", "function": {
                "name": "foundation_probe",
                "description": "A no-side-effect capability diagnostic.",
                "parameters": {"type": "object", "properties": {}, "additionalProperties": false}
            }}],
            "tool_choice": "auto",
            "max_tokens": 16
        }))
    } else {
        client.get(endpoint)
    };
    if let Some(credential) = &request.credential {
        outgoing = outgoing.bearer_auth(credential);
    }
    let response = match outgoing.send() {
        Ok(response) => response,
        Err(_) => return Ok(failed("Provider connection could not be completed.")),
    };
    let status = response.status();
    if status.is_redirection() {
        return Ok(failed("Provider redirect was refused."));
    }
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Ok(failed("Provider rejected the credential (HTTP 401)."));
    }
    if !status.is_success() {
        return Ok(failed(format!(
            "Provider returned HTTP {}.",
            status.as_u16()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Ok(failed(
            "Provider response exceeded the diagnostic size limit.",
        ));
    }
    let mut body = Vec::new();
    response
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| {
            AppError::new(
                "response_read",
                "Provider response could not be read safely.",
            )
        })?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Ok(failed(
            "Provider response exceeded the diagnostic size limit.",
        ));
    }
    let json: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => return Ok(failed("Provider returned malformed JSON.")),
    };

    if !request.generation_probe {
        let Some(models) = json.get("data").and_then(serde_json::Value::as_array) else {
            return Ok(ProbeResult {
                status: ProbeStatus::Limited,
                detail: "Provider responded but model discovery was not observed.".into(),
                capabilities: vec![],
                observed_project_path: None,
            });
        };
        let model_found = models.iter().any(|entry| {
            entry
                .get("id")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|id| id == request.model)
        });
        return Ok(if model_found {
            ProbeResult {
                status: ProbeStatus::Connected,
                detail: "Provider model discovery responded.".into(),
                capabilities: vec!["modelDiscovery".into()],
                observed_project_path: None,
            }
        } else {
            ProbeResult {
                status: ProbeStatus::Limited,
                detail: "Provider responded but did not advertise the configured model.".into(),
                capabilities: vec!["modelUnverified".into()],
                observed_project_path: None,
            }
        });
    }

    let Some(message) = json.pointer("/choices/0/message") else {
        return Ok(failed(
            "Provider response did not match the expected chat protocol.",
        ));
    };
    if message.get("role").and_then(serde_json::Value::as_str) != Some("assistant") {
        return Ok(failed(
            "Provider response did not match the expected chat protocol.",
        ));
    }
    let has_tool_call = message
        .get("tool_calls")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|calls| calls.iter().any(valid_tool_call));
    let has_chat_content = message
        .get("content")
        .and_then(serde_json::Value::as_str)
        .is_some();
    if !has_chat_content && !has_tool_call {
        return Ok(failed(
            "Provider response did not match the expected chat protocol.",
        ));
    }
    let capabilities = if has_tool_call {
        vec!["chat".into(), "toolCalling".into()]
    } else {
        vec!["chat".into()]
    };
    Ok(ProbeResult {
        status: if has_tool_call {
            ProbeStatus::Connected
        } else {
            ProbeStatus::Limited
        },
        detail: if has_tool_call {
            "Provider chat and tool-calling were observed."
        } else {
            "Provider chat responded, but tool-calling was not observed."
        }
        .into(),
        capabilities,
        observed_project_path: None,
    })
}

fn valid_tool_call(value: &serde_json::Value) -> bool {
    value.get("type").and_then(serde_json::Value::as_str) == Some("function")
        && value
            .get("id")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|id| !id.is_empty() && id.len() <= 200)
        && value
            .pointer("/function/name")
            .and_then(serde_json::Value::as_str)
            == Some("foundation_probe")
        && value
            .pointer("/function/arguments")
            .and_then(serde_json::Value::as_str)
            .and_then(|arguments| serde_json::from_str::<serde_json::Value>(arguments).ok())
            .and_then(|arguments| arguments.as_object().cloned())
            .is_some_and(|arguments| arguments.is_empty())
}

fn failed(detail: impl Into<String>) -> ProbeResult {
    ProbeResult {
        status: ProbeStatus::Failed,
        detail: detail.into(),
        capabilities: vec![],
        observed_project_path: None,
    }
}
