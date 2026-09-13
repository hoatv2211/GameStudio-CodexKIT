# Backend Health and Safe Diagnostics Design

**Status:** Approved for implementation through the user's delegated recommended-option approval
**Date:** 2026-09-09
**Repository:** `GameStudio-CodexKIT` repository root
**Branch snapshot:** `dev/app` at `9240f8bf6ab0316a776f68641618079f84cbdb05`
**Commit policy:** Ask. This approval does not authorize commit, push, publish, service control, provider calls, credentials, or destructive cleanup.

## Outcome

Replace the Backend page's renderer-derived and hard-coded diagnostics with one bounded, read-only snapshot owned by repository-root `backend/`. The page remains immediately after Settings, reports only observed evidence, works in English and Vietnamese, and never exposes paths, credentials, raw errors, command output, prompts, or provider responses.

This is the recommended next parity slice because safe scheduled execution and file-to-provider attachments both need a trustworthy backend-status contract. It improves a visible existing page without introducing autonomous work or new disclosure authority.

## Approaches considered

1. **Recommended: one `get_backend_health` snapshot.** Root `backend/` derives storage, queue, policy, provider-configuration, and runtime inventory state at one observation time. Tauri forwards the typed result and React only renders it.
2. **Extend `list_runtimes`.** Rejected because storage, queue, and policy are not runtime properties and would create a misleading mixed contract.
3. **Compose diagnostics in React.** Rejected because renderer task counts and settings are projections, not authoritative backend evidence.

## Architecture

### Backend-owned response

`GameStudioBackend::get_backend_health()` returns:

```rust
pub struct BackendHealthSnapshot {
    pub source: BackendHealthSource,
    pub observed_at: String,
    pub storage: StorageHealth,
    pub queue: QueueHealth,
    pub policy: PolicyHealth,
    pub provider_configured: Option<bool>,
    pub runtimes: Vec<RuntimeInfo>,
}

pub enum BackendHealthSource { Native, Preview }
pub enum HealthAvailability { Ready, Limited, Unavailable }
pub enum StorageHealthCode {
    StorageReady,
    StorageMissing,
    StorageUnreadable,
    StorageCorrupt,
    StorageVersion,
    StorageLimited,
    PreviewUnavailable,
}
pub enum OwnerLockState { Held, Unavailable }
pub enum QueueState { Idle, Active, Unavailable }
pub enum PolicyHealthCode { PolicyReady, PolicyUnavailable, PreviewUnavailable }

pub struct StorageHealth {
    pub status: HealthAvailability,
    pub code: StorageHealthCode,
    pub schema_version: Option<u32>,
    pub owner_lock: OwnerLockState,
}

pub struct QueueHealth {
    pub state: QueueState,
    pub active_task_count: Option<u16>,
    pub queued_count: Option<u16>,
    pub running_count: Option<u16>,
    pub waiting_input_count: Option<u16>,
    pub waiting_approval_count: Option<u16>,
    pub interrupted_count: Option<u16>,
}

pub struct PolicyHealth {
    pub status: HealthAvailability,
    pub code: PolicyHealthCode,
    pub mode: Option<String>,
}
```

All enums serialize with camel-case values. Native snapshots always use `source: native`; `preview` exists in the shared frontend contract so the web preview can explicitly report unavailable native evidence without presenting fake health.

### Truthful derivation

- `observedAt` is one RFC3339 timestamp created when snapshot collection begins.
- Storage performs one bounded `workspace.json` read through the existing `Storage` API, then validates the workspace document and settings. Success is `ready/storageReady`; allowlisted error codes map to safe limited states. Raw `AppError.message` never crosses the boundary.
- `schemaVersion` is returned only after valid JSON object decoding. It is not a filesystem path or secret.
- `ownerLock` is `held` for a live native backend because construction retains `StorageOwner` for its lifetime.
- Queue counts come from `Core.sessions`. Active means `Queued`, `Running`, `WaitingInput`, or `WaitingApproval`; `Interrupted` is reported separately and is not active.
- `providerConfigured` means only that at least one non-secret provider preset exists. It is `null` when the persisted workspace cannot be validated, and never means reachable, authenticated, or connected.
- Policy is `ready/governed_developer` only when the current persisted settings validate. If storage/settings cannot be validated, policy is unavailable.
- Runtime rows reuse one private inventory helper. Codex CLI and OpenAI-compatible remain `unverified`; Hermes remains `unavailable`. Tool capability metadata is not executable readiness.

Snapshot collection locks `Core` only long enough to copy queue counts and the storage handle/root, then releases it before bounded disk I/O and JSON validation. It never acquires the runtime-handle lock, scans projects, probes a process, calls a provider, retries I/O, or starts a service.

### Web preview

The preview bridge returns a typed snapshot with `source: preview`, unavailable storage/queue/policy evidence, unavailable runtimes, and the current in-memory provider-configured boolean. The Backend page displays a localized preview notice. Zero counts are not invented: unavailable queue counts are `null`.

### Frontend

`BackendPanel` receives only `loadHealth?: () => Promise<BackendHealthSnapshot>`. It no longer accepts renderer settings, provider state, or active-task count. The page provides:

- Manual refresh with the existing stale-response generation guard.
- A source-aware preview notice.
- Three runtime rows with explicit `Unverified`, `Not configured`, or `Unavailable` labels.
- Storage status and safe localized reason, queue state and authoritative counts, owner-lock state, effective policy, provider metadata state, and observation freshness.
- Loading, retryable error, ready, limited, and preview-unavailable states.

The section exposes `aria-busy` while loading; loading and preview notices use live status semantics, errors use alert semantics, runtime rows are a semantic list with runtime-specific badge names, and diagnostic facts use definition-list semantics. Observation time uses `<time dateTime>` with localized formatting and a safe unavailable fallback. Badge color is never the only status signal, focus is not moved during refresh, and compact rows wrap without horizontal overflow at zoomed or narrow layouts.

Stable backend codes are mapped to translation keys. Unknown enum values and arbitrary backend text fall back to localized unavailable copy and are never rendered verbatim.

## Security and negative scope

The response must not contain storage roots, filenames, project/session/task IDs, provider names, endpoints, models, environment values, command lines, raw command output, prompts, credential presence/value, MCP responses, or raw error messages.

This slice does not add polling, process discovery, provider probing, provider tools, file attachments, scheduled execution, service controls, auto-repair, installation, remote workspaces, or generic execute/read/write/fetch IPC. Reusable code stays in root `backend/`; `app/src-tauri` remains a thin typed host; `app/backend` remains absent.

## Testing

Rust tests prove healthy derivation, safe corruption mapping, active-status counting, provider boolean-only projection, runtime inventory stability, and serialized redaction. Frontend tests prove exact no-argument IPC, truthful preview state, safe code-to-copy mapping, stale refresh suppression, English default, and Vietnamese parity.

Focused checks run before full repository gates. Runtime visual evidence remains `BLOCKED` unless the native app is explicitly launched and observed.

## Acceptance criteria

1. The Backend page loads one typed snapshot from `get_backend_health` and does not derive backend truth from React state.
2. Native storage, queue, owner lock, policy, provider metadata, runtime inventory, and observation time are truthful and internally consistent.
3. Preview mode is visibly identified and never reports native evidence as ready.
4. No returned or rendered diagnostic contains a path, secret, raw error, command output, prompt, provider endpoint/model, or identifier.
5. English remains canonical/default and Vietnamese has exact key parity.
6. Root `backend/` owns reusable logic, Tauri is a thin forwarder, and `app/backend` is absent.
7. Focused frontend and Rust tests, frontend typecheck/build/i18n, Rust fmt/test/clippy, repository gates, and `git diff --check` have fresh exit-code evidence.
