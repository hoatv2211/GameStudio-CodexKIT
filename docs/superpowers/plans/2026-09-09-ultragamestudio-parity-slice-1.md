# UltraGameStudio Parity Slice 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the first usable Game Studio vertical slice with UltraGameStudio's three-region workflow, English-first/Vietnamese UI, a root `backend/` library, Codex CLI and OpenAI-compatible chat runtimes, bounded project context, session history, and evidence results.

**Architecture:** Extract the existing Rust foundation into one in-process `game-studio-backend` crate at repository root, keep `app/src-tauri` as a thin typed IPC host, and normalize both runtimes into one persisted `TaskEvent` stream. Rebuild the React shell as focused components around a reducer/store; do not transplant upstream multi-thousand-line panels or create a second skill tree.

**Tech Stack:** Rust 2021, Cargo virtual workspace, Tauri 2, React 18, TypeScript, Vite, Fluent UI 9, Vitest, Testing Library, reqwest/rustls, Windows process APIs only where required for child-tree cancellation.

**Spec:** `docs/superpowers/specs/2026-09-09-ultragamestudio-parity-vertical-slice-design.md`

## Global Constraints

- Reference snapshot is UltraGameStudio commit `6ec4cf7d3775ba4663534238e431296b37b6c446`; use it as a feature/interaction reference and record every adapted or copied file in `app/UPSTREAM_PROVENANCE.json`.
- Preserve the existing foundation's six IPC behaviors and all passing provider/MCP/project/state tests while moving code.
- Root `backend/` is an in-process library, not a service, sidecar, or external binary.
- `app/src-tauri` owns only Tauri lifecycle, app-data path resolution, command wrappers, event emission and `spawn_blocking`.
- Never expose a generic shell, filesystem, HTTP, credential, database, service-control, Unity-mutation, commit, push, publish or dangerous-bypass IPC command.
- `en-US` is the default canonical locale; `vi-VN` must have exactly the same key set and must be selectable at runtime.
- Credentials are transient; never write them to workspace JSON, session files, localStorage, logs, screenshots or test artifacts.
- Only the selected project root may be inspected or edited; reject path escape, UNC/network, reparse/symlink escape and control characters.
- Preserve unrelated dirty/untracked work. Do not commit, push, publish, install the produced package, start/stop existing services, read `.env`, or contact a real provider/Unity endpoint.
- Use one writer per owned file: `backend/**`, `app/src-tauri/**`, `app/src/**`; the integrator owns root `Cargo.toml`, `Cargo.lock`, `.gitignore`, CI, shared wire contracts and governance tests.
- A local PASS requires command, exit code and artifact path where applicable; missing real Codex/provider/Unity evidence remains `BLOCKED`.

---

### Task 1: Extract the existing foundation into `backend/`

**Files:**
- Create: `Cargo.toml`
- Create: `backend/Cargo.toml`
- Create: `backend/src/lib.rs`
- Move/adapt: `app/src-tauri/src/state.rs`, `project.rs`, `network.rs`, `provider.rs`, `mcp.rs` to `backend/src/` with behavior unchanged
- Modify: `app/src-tauri/Cargo.toml`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/main.rs`
- Move: `app/src-tauri/tests/foundation.rs` to `backend/tests/foundation.rs`; create `app/src-tauri/tests/shell.rs` for host-only coverage
- Modify: `app/build.bat`, `app/run.bat`, `app/README.md`, `.gitignore`, `tests/governance/test_app_distribution_boundary.py`
- Preserve for restore: `app/src-tauri/Cargo.lock` and the pre-task file/hash manifest under ignored `evidence/local/`

**Interfaces:**
- `backend/src/lib.rs` publicly exports `mcp`, `network`, `project`, `provider`, `state` and the existing public structs/functions so moved tests compile without semantic rewrites.
- `app/src-tauri` depends on `game-studio-backend = { path = "../../backend" }` and retains only `tauri`, `serde` and host-specific dependencies.
- Root `Cargo.toml` is a virtual workspace with `members = ["backend", "app/src-tauri"]`, `default-members = ["backend", "app/src-tauri"]`, and `resolver = "2"`.

- [ ] **Step 1: Capture the restore manifest and write the extraction test.**

Run:

```powershell
$paths = @('app/src-tauri/Cargo.toml','app/src-tauri/Cargo.lock','app/src-tauri/src','app/src-tauri/tests','app/build.bat','app/run.bat','app/README.md')
New-Item -ItemType Directory -Force evidence/local | Out-Null
Get-FileHash -Algorithm SHA256 ($paths | ForEach-Object { Get-ChildItem -LiteralPath $_ -File -Recurse -ErrorAction SilentlyContinue }) |
  ConvertTo-Json | Set-Content evidence/local/slice-1-foundation-manifest.json
```

Add a Rust test in `backend/tests/foundation.rs` that imports `game_studio_backend::state::SCHEMA_VERSION`, opens a temporary state path, and asserts the default snapshot has schema version 1 and empty collections. The test must initially fail because the crate does not exist.

- [ ] **Step 2: Run the focused test to verify RED.**

Run `cargo test --manifest-path backend/Cargo.toml --test foundation default_workspace_is_schema_one -- --exact`. Expected: Cargo reports the missing manifest/crate.

- [ ] **Step 3: Create the virtual workspace and move the modules mechanically.**

Use `apply_patch` to create the two manifests and `backend/src/lib.rs`:

```toml
# Cargo.toml
[workspace]
members = ["backend", "app/src-tauri"]
default-members = ["backend", "app/src-tauri"]
resolver = "2"
```

```toml
# backend/Cargo.toml
[package]
name = "game-studio-backend"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
name = "game_studio_backend"

[dependencies]
atomicwrites = "0.4"
chrono = { version = "0.4", default-features = false, features = ["clock", "std"] }
fs2 = "0.4"
reqwest = { version = "0.12", default-features = false, features = ["blocking", "json", "rustls-tls"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
url = "2"
uuid = { version = "1", features = ["v4"] }

[dev-dependencies]
tempfile = "3"
```

Copy the five existing modules into `backend/src/`, change `crate::` references only where the new crate name requires it, and expose them from `backend/src/lib.rs`. Change the Tauri host imports from local modules to `game_studio_backend::{mcp, provider, state}`. Keep `AppState` as a host wrapper around `Mutex<Result<WorkspaceStore, AppError>>` during this task so degraded startup behavior is unchanged.

- [ ] **Step 4: Move tests by ownership and keep host tests narrow.**

Move all foundation protocol/state/project/provider/MCP tests into `backend/tests/foundation.rs` and update imports to `game_studio_backend`. Keep only `offload`, Tauri command registration and setup failure characterization in `app/src-tauri/tests/shell.rs`.

- [ ] **Step 5: Update packaging paths and distribution boundary.**

Change `app/build.bat` and `app/run.bat` to use `%CD%\..\target\release\game-studio-desktop.exe`; change README commands to `cargo test --workspace --locked` and artifact paths to `target/release/...`. Add `/target/`, `backend/.env*`, `backend/.venv/`, and backend cache/build ignores without ignoring `backend/src` or `backend/tests`. Extend the boundary test to assert both `app` and `backend` markers are absent from generated Codex/Hermes outputs.

- [ ] **Step 6: Run the extraction verification.**

Run:

```powershell
cargo test --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
python -B -m unittest tests.governance.test_app_distribution_boundary -v
```

Expected: all moved foundation tests pass; the boundary test passes; no generated adapter contains `app/` or `backend/`; root `target/` contains the Rust artifacts.

- [ ] **Step 7: Checkpoint diff and ask before any commit.**

Inspect `git diff --stat`, `git status --short`, and the manifest hashes. Do not execute `git commit` without explicit commit authorization.

### Task 2: Add v2 settings, sessions and normalized task contracts

**Files:**
- Create: `backend/src/model.rs`, `backend/src/storage.rs`, `backend/src/task.rs`
- Modify: `backend/src/lib.rs`, `backend/src/state.rs`
- Create: `backend/tests/task_contract.rs`, `backend/tests/storage_migration.rs`
- Create: `app/src/studio/types.ts`, `app/src/studio/taskEvents.ts`

**Interfaces:**
- Rust types serialize camelCase and reject unknown fields at IPC boundaries.
- `TaskStatus` variants are `Idle`, `Queued`, `Running`, `WaitingInput`, `WaitingApproval`, `Completed`, `Failed`, `Cancelled`, `Interrupted`.
- `TaskEvent` has `{ schemaVersion: 1, taskId, sessionId, sequence, timestamp, runtime, kind }`.
- `TaskEventKind` includes `TaskStarted`, `AssistantDelta { text }`, `AssistantMessage { text }`, `ToolStarted { label }`, `ToolFinished { label, status }`, `ApprovalRequested { action, risk }`, `UserInputRequested { prompt }`, `FileChangeObserved { path, kind }`, `CommandResult { command, exitCode, artifactPath }`, `RuntimeWarning { code, message }`, `TaskCompleted`, `TaskFailed { code, message }`, `TaskCancelled`.
- `TaskController::transition(status, event_kind)` rejects terminal-state transitions and assigns strictly increasing sequence numbers.
- `Storage::migrate_v1_to_v2` adds `settings.locale = "en-US"`, `settings.safetyMode = "governed_developer"`, `settings.defaultRuntime = "codex-cli"` without rewriting unknown user data.

- [ ] **Step 1: Write failing state-machine and migration tests.**

Add tests for `running -> completed`, `running -> cancelled`, rejection of `completed -> running`, sequence `1,2,3`, migration defaults, corrupt-source preservation, and missing/extra locale key metadata. Run `cargo test --manifest-path backend/Cargo.toml --test task_contract --test storage_migration`; expected RED for missing types/functions.

- [ ] **Step 2: Implement pure model and transition logic.**

Use a serde tagged enum and a single transition table:

```rust
pub fn can_transition(from: TaskStatus, to: TaskStatus) -> bool {
    matches!((from, to),
        (TaskStatus::Idle, TaskStatus::Queued) |
        (TaskStatus::Queued, TaskStatus::Running) |
        (TaskStatus::Running, TaskStatus::WaitingInput) |
        (TaskStatus::Running, TaskStatus::WaitingApproval) |
        (TaskStatus::Running, TaskStatus::Completed) |
        (TaskStatus::Running, TaskStatus::Failed) |
        (TaskStatus::Running, TaskStatus::Cancelled) |
        (TaskStatus::WaitingInput, TaskStatus::Running) |
        (TaskStatus::WaitingInput, TaskStatus::Cancelled) |
        (TaskStatus::WaitingApproval, TaskStatus::Running) |
        (TaskStatus::WaitingApproval, TaskStatus::Cancelled))
}
```

`TaskController` owns a `HashMap<TaskId, TaskRecord>` and never accepts an event with a stale task ID or non-increasing sequence.

- [ ] **Step 3: Implement bounded v2 storage.**

Keep atomic replacement and the existing single-writer lock. Store `workspace.json`, `sessions/index.json`, `sessions/<id>/events.jsonl`, `snapshot.json`, and `results.json`. Bound total event bytes to 32 MiB, one message to 256 KiB, and a session to 10,000 events. Use `serde_json::from_slice` with `deny_unknown_fields` for structured records and preserve corrupt source files unchanged.

- [ ] **Step 4: Add frontend wire types and event reducer tests.**

Implement `reduceTaskEvent(state, event)` in `app/src/studio/taskEvents.ts`; merge deltas by `taskId`, ignore stale sequences and events for inactive tasks, and turn terminal events into stable status. Test all event kinds with Vitest before wiring UI.

- [ ] **Step 5: Run focused tests and inspect persistence.**

Run backend task/storage tests, `npm.cmd test -- --run src/studio/taskEvents.test.ts`, and inspect a temporary session tree. Expected: tests PASS and no credential field is serializable in the persisted structs.

### Task 3: Add governed project context, files, changes and results

**Files:**
- Create: `backend/src/policy.rs`, `backend/src/workspace.rs`
- Modify: `backend/src/lib.rs`, `backend/src/project.rs`
- Create: `backend/tests/workspace_policy.rs`, `backend/tests/change_evidence.rs`
- Create: `app/src/studio/contextTypes.ts`, `app/src/studio/contextReducer.ts`

**Interfaces:**
- `WorkspacePolicy::validate_root(path) -> Result<CanonicalProjectRoot, AppError>`.
- `WorkspaceFiles::list(root, ListFilesRequest) -> Result<Vec<FileEntry>, AppError>` with depth 8, 500 entries and 256 KiB aggregate metadata bounds.
- `WorkspaceFiles::read_text(root, relative_path) -> Result<TextPreview, AppError>` with 256 KiB UTF-8 limit and binary classification.
- `ChangeCollector::capture_baseline(root) -> Result<Baseline, AppError>` and `collect(root, baseline) -> Result<Vec<ChangeRecord>, AppError>`.
- `ResultRecord` stores command label, exit code, duration, safe summary and optional artifact path.

- [ ] **Step 1: Write RED tests for confinement and evidence.**

Cover relative traversal, absolute foreign path, UNC/network path, reparse/symlink escape, ignored `.git`/`node_modules`/`target`, binary preview, depth/entry/byte bounds, pre-existing dirty file classification and new session file classification.

- [ ] **Step 2: Implement policy and bounded traversal.**

Canonicalize the root once, resolve candidate paths with `canonicalize`, require `candidate.starts_with(root)`, reject reparse points on Windows, and convert all returned paths to slash-normalized relative paths. Do not expose raw OS error bodies.

- [ ] **Step 3: Implement baseline-aware changes.**

Capture `git status --porcelain=v1 -z` with `Command::new("git").args(["status", ...])`, never via a shell. Store baseline path/status hashes. On collection, label files `preExisting`, `addedBySession`, `modifiedBySession`, `deletedBySession` only when the baseline and current state prove it; otherwise label `unknown`.

- [ ] **Step 4: Add frontend context reducers and tests.**

Represent `Files`, `Changes`, and `Results` as typed states with loading/empty/error/ready variants. Never parse raw command output in React.

- [ ] **Step 5: Run focused backend/frontend tests.**

Run `cargo test --manifest-path backend/Cargo.toml --test workspace_policy --test change_evidence` and the two Vitest files. Expected: no path escapes and no fake PASS result.

### Task 4: Implement the runtime adapter contract and Codex CLI adapter

**Files:**
- Create: `backend/src/runtime/mod.rs`, `backend/src/runtime/codex_cli.rs`
- Modify: `backend/src/task.rs`, `backend/src/lib.rs`, `backend/Cargo.toml`
- Create: `backend/tests/codex_cli.rs`, `backend/tests/fixtures/fake-codex.ps1`

**Interfaces:**
- `RuntimeKind = CodexCli | OpenAiCompatible | Hermes`.
- `RuntimeRequest { task_id, session_id, project_root, prompt, model, environment }`.
- `RuntimeAdapter::start(request, EventSink) -> Result<RuntimeHandle, AppError>`.
- `RuntimeHandle::cancel() -> Result<(), AppError>` is idempotent.
- `CodexCliAdapter` runs `codex exec --json --color never --sandbox workspace-write -C <root> -` with prompt bytes on stdin, parses bounded JSONL, and maps unknown lines to `RuntimeWarning { code: "unrecognized_output" }`.

- [ ] **Step 1: Write a fake executable and RED adapter tests.**

The PowerShell fixture emits task start, two assistant deltas, a tool summary, malformed JSON, a completion line, and optionally sleeps until a cancellation marker. Test argv (no shell metacharacter expansion), project cwd, prompt stdin, malformed-line warning, nonzero exit, oversize-line rejection and idempotent cancellation.

- [ ] **Step 2: Implement process spawning and JSONL mapping.**

Use `std::process::Command` with `.args([...])`, `.current_dir(root)`, piped stdin/stdout/stderr and a bounded reader thread. Never use `cmd.exe /c`, PowerShell `Invoke-Expression`, or string-built command lines. Redact stderr before emitting it. On Windows, use a Job Object helper behind `cfg(windows)`; on other platforms, kill the direct child and document the reduced tree guarantee in tests.

- [ ] **Step 3: Wire cancellation and late-event rejection.**

Use `Arc<AtomicBool>` plus task generation IDs. Mark cancellation before killing the child; the controller ignores all subsequent events for that attempt.

- [ ] **Step 4: Run adapter tests and local CLI capability discovery.**

Run only `codex --version` and `codex doctor --summary` as local read-only discovery. Do not send a model prompt. Record real CLI availability as Snapshot; if auth or runtime is unavailable, record BLOCKED.

### Task 5: Implement the OpenAI-compatible streaming adapter

**Files:**
- Create: `backend/src/runtime/provider_chat.rs`
- Modify: `backend/src/runtime/mod.rs`, `backend/src/provider.rs`, `backend/src/lib.rs`, `backend/Cargo.toml`
- Create: `backend/tests/provider_chat.rs`, `backend/tests/fixtures/provider_server.rs` or a loopback fake-server helper

**Interfaces:**
- `ProviderChatRequest { endpoint, model, credential, messages, timeout_ms }`.
- `ProviderChatAdapter::start(request, sink) -> Result<RuntimeHandle, AppError>`.
- Request body is OpenAI-compatible `chat/completions` with `stream: true`; response parser accepts `data: {json}` lines and `[DONE]`.
- Tool calls are mapped to `RuntimeWarning { code: "tool_execution_blocked" }`, never executed.

- [ ] **Step 1: Write RED fake-server tests.**

Cover normal deltas, multi-turn messages, malformed SSE, 401, 429, timeout, redirect rejection, response-size bound, credential non-persistence and cancellation. Bind only an ephemeral loopback port.

- [ ] **Step 2: Implement bounded SSE and endpoint policy.**

Reuse `network::validate_endpoint`, disable redirects, set connect/request timeouts, cap body and line sizes, and redact all error details. Pass the credential only in the in-memory request header.

- [ ] **Step 3: Map deltas and terminal events into the shared controller.**

Use the same `EventSink` and generation token as Codex. A provider response cannot invoke a file, shell, MCP or Unity operation in this slice.

- [ ] **Step 4: Run provider tests and verify no secret artifact.**

Run focused tests and scan the temporary storage directory for the credential literal; expected zero matches.

### Task 6: Thin Tauri host and typed IPC/event bridge

**Files:**
- Modify: `app/src-tauri/src/lib.rs`, `app/src-tauri/src/main.rs`, `app/src-tauri/Cargo.toml`
- Create: `app/src-tauri/tests/shell.rs`
- Modify: `app/src/bridge.ts`, `app/src/types.ts`

**Interfaces:**
- `AppState { backend: Mutex<Result<GameStudioBackend, AppError>> }` preserves degraded startup rather than failing setup.
- Commands: `list_runtimes`, `list_skill_catalog`, `create_session`, `list_sessions`, `start_task`, `cancel_task`, `send_session_turn`, `list_project_files`, `read_project_file`, `get_session_changes`, `get_session_results` in addition to the six existing commands.
- Tauri event: `game-studio://task-event` carries serialized `TaskEvent` only.
- Frontend bridge exposes typed methods and `subscribeTaskEvents(listener): Promise<UnlistenFn>`; preview mode returns explicit `unverified`/`unavailable` results and never calls network/filesystem.

- [ ] **Step 1: Write RED shell contract tests.**

Assert that command request/response structs use camelCase, unknown fields fail, event names are stable, and the host does not expose a generic execute/read/write command.

- [ ] **Step 2: Move orchestration into `GameStudioBackend`.**

Keep app-data path resolution and `spawn_blocking` in Tauri; construct the backend with the path and inject an event callback. Preserve MCP cleanup capacity, state-lock errors and all existing six commands.

- [ ] **Step 3: Add typed bridge methods and listener.**

Use `invoke<T>` and `listen<TaskEvent>('game-studio://task-event', ...)`; unsubscribe on unmount and invalidate stale task generations.

- [ ] **Step 4: Run Rust shell and frontend bridge tests.**

Run `cargo test --workspace --locked --test shell` and `npm.cmd test -- --run src/bridge.test.ts`; expected: no raw Tauri event leaks into UI state.

### Task 7: English-first/Vietnamese i18n and focused studio state

**Files:**
- Create: `app/src/i18n/en-US.ts`, `app/src/i18n/vi-VN.ts`, `app/src/i18n/index.ts`, `app/src/i18n/i18n.test.ts`
- Create: `app/src/studio/store.ts`, `app/src/studio/store.test.ts`
- Modify: `app/src/main.tsx`, `app/src/types.ts`
- Create: `app/check-i18n.cjs`

**Interfaces:**
- `Locale = 'en-US' | 'vi-VN'`; `DEFAULT_LOCALE = 'en-US'`.
- `t(key, vars?)` resolves only canonical English keys and selected locale; missing Vietnamese key throws in tests/build.
- `StudioState` contains `locale`, `activeProjectId`, `activeSessionId`, `runtime`, `taskById`, `messagesBySession`, `files`, `changes`, `results`, `sidebar`, `rightPaneTab`.
- `dispatch({ type: 'task_event', event })` delegates to `reduceTaskEvent`.

- [ ] **Step 1: Write RED locale parity tests.**

Test default English, Vietnamese switch, exact key-set equality, interpolation, `Intl` date/count formatting and no visible fallback marker. Run `node app/check-i18n.cjs`; expected RED because catalogs do not exist.

- [ ] **Step 2: Implement catalogs and locale persistence.**

Keep all visible shell, state, error, button, status, Backend and runtime labels in catalogs. Persist only locale and safe settings through the existing bridge, never in raw localStorage for native mode.

- [ ] **Step 3: Implement the studio reducer/store.**

Use immutable reducer actions for session creation, active session, runtime selection, event ingestion, pane tabs, locale and layout. Make task events idempotent by `taskId + sequence`.

- [ ] **Step 4: Run i18n/store tests and build key parity.**

Run `npm.cmd test -- --run src/i18n/i18n.test.ts src/studio/store.test.ts` and `node app/check-i18n.cjs`; expected PASS with zero missing keys.

### Task 8: Build the three-region shell and Backend/Settings navigation

**Files:**
- Create: `app/src/components/AppShell.tsx`, `Sidebar.tsx`, `ProjectSelector.tsx`, `SessionList.tsx`, `StatusBar.tsx`
- Create: `app/src/panels/SettingsPanel.tsx`, `BackendPanel.tsx`
- Modify: `app/src/App.tsx`, `app/src/styles.css`
- Create: `app/src/components/AppShell.test.tsx`, `app/src/panels/BackendPanel.test.tsx`

**Interfaces:**
- `AppShell` receives `StudioStore` state/actions and renders `<Sidebar />`, center slot, `<ProjectContextPane />`, `<StatusBar />`.
- Sidebar order is exactly Sessions, Expert Roles, Scheduled Tasks, Settings, Backend; Backend immediately follows Settings.
- Backend panel consumes `listRuntimes` and safe storage/task health and renders no raw credentials.
- Responsive behavior: at `< 1024px`, right pane becomes a drawer; at `< 860px`, sidebar collapses but New Task, active session and status remain reachable.

- [ ] **Step 1: Write RED shell tests.**

Assert English default labels, Backend order, keyboard focus, empty session/project states, responsive pane toggles and Vietnamese rerender after locale action.

- [ ] **Step 2: Implement focused components with Fluent UI.**

Keep components below 400 lines; use existing Fluent icons and semantic buttons. Do not copy upstream `Sidebar.tsx` or `AIDock.tsx`.

- [ ] **Step 3: Implement Settings and Backend pages.**

Settings exposes locale, default runtime and safety mode. Backend shows Codex CLI availability, provider configured/unconfigured, task count, storage health and policy mode using localized safe values.

- [ ] **Step 4: Run component tests and Vite typecheck.**

Run focused Vitest plus `npm.cmd run typecheck`; expected PASS and no hard-coded non-English visible strings in these files.

### Task 9: Build AI Dock, composer, runtime switch and session history

**Files:**
- Create: `app/src/panels/AIDock.tsx`, `MessageTimeline.tsx`, `ToolActivityCard.tsx`, `Composer.tsx`, `RuntimeSelector.tsx`
- Create: `app/src/panels/AIDock.test.tsx`, `Composer.test.tsx`
- Modify: `app/src/studio/store.ts`, `app/src/bridge.ts`, `app/src/styles.css`

**Interfaces:**
- `AIDock` accepts `sessionId`, `runtime`, `messages`, `taskStatus`, `onSend`, `onCancel`, `onApproval`, `onUserInput`.
- `Composer` emits `{ prompt, attachments: AttachmentRef[], skillIds: string[] }`; attachment references are bounded project-relative paths, not arbitrary bytes.
- Runtime selector offers Codex CLI and OpenAI-compatible provider; Hermes is shown as unavailable until its adapter exists.
- Sending creates a queued task, subscribes to events, merges deltas and disables duplicate send while running.

- [ ] **Step 1: Write RED interaction tests.**

Cover empty composer, send/cancel, streamed delta merge, tool-card display, waiting approval, failed retry, runtime switch invalidation, `/skills` trigger and keyboard submit.

- [ ] **Step 2: Implement timeline and activity cards.**

Render message text safely as text/Markdown-lite with no `innerHTML`; show event kind, timestamp and evidence links from typed records.

- [ ] **Step 3: Implement composer and runtime selector.**

Use textarea, explicit Attach/Skills/Context controls, bounded draft persistence and localized labels. Clear transient provider credential when endpoint/model changes.

- [ ] **Step 4: Connect start/cancel IPC and event subscription.**

On unmount, unsubscribe and invalidate generation. On task terminal event, refresh history and results. On startup, mark orphaned running tasks interrupted.

- [ ] **Step 5: Run focused UI tests and build.**

Run the two Vitest files, `npm.cmd run typecheck`, and `npm.cmd run build`.

### Task 10: Build project files, Changes and Results right pane

**Files:**
- Create: `app/src/panels/ProjectContextPane.tsx`, `ProjectFileTree.tsx`, `SessionChanges.tsx`, `SessionResults.tsx`
- Create: `app/src/panels/ProjectContextPane.test.tsx`, `SessionChanges.test.tsx`, `SessionResults.test.tsx`
- Modify: `app/src/studio/contextReducer.ts`, `app/src/bridge.ts`, `app/src/styles.css`

**Interfaces:**
- `ProjectContextPane` has tabs `files | changes | results` and typed loading/empty/error states.
- File selection calls `readProjectFile(relativePath)` only after backend validation.
- Changes show status (`preExisting`, `addedBySession`, `modifiedBySession`, `deletedBySession`, `unknown`) and bounded unified diff.
- Results show command label, exit code, duration, safe summary and artifact path; exit 0 is not labeled regression PASS without the associated test contract.

- [ ] **Step 1: Write RED pane tests.**

Cover tree expansion, path display, binary/oversize preview, changed-file badges, tab switching, result exit-code rendering and no raw secret/error body.

- [ ] **Step 2: Implement typed pane and lazy loading.**

Keep tree rendering bounded and virtuality-free for the 500-entry cap. Use explicit refresh and retry actions.

- [ ] **Step 3: Wire project context bridge methods.**

Refresh on active project/session change; ignore late responses when selection generation changes.

- [ ] **Step 4: Run pane tests and verify narrow-window CSS.**

Run focused Vitest and capture a browser preview in English and Vietnamese at 1180px and 840px widths.

### Task 11: Expose canonical KIT skill catalog and provenance

**Files:**
- Create: `backend/src/skill_catalog.rs`, `backend/tests/skill_catalog.rs`
- Create: `app/src/panels/SkillPicker.tsx`, `app/src/panels/SkillPicker.test.tsx`
- Create: `app/UPSTREAM_PROVENANCE.json`, `app/THIRD_PARTY_NOTICES.md`
- Modify: `backend/src/lib.rs`, `app/src/bridge.ts`, `app/src/panels/Composer.tsx`

**Interfaces:**
- `list_skill_catalog()` returns `{ id, name, description, risk, maturity, localeText }` from canonical `skills/*/SKILL.md` frontmatter only.
- Internal maintenance skills are filtered from project-facing catalog.
- Composer `/skills` inserts only skill IDs into `TaskRequest`; full skill files stay backend-owned.
- Provenance JSON records upstream commit, path, mode and license; the notice includes the full MIT text if source is copied.

- [ ] **Step 1: Write RED catalog and boundary tests.**

Assert canonical skill discovery, internal-skill filtering, stable IDs, missing-frontmatter rejection and no app/backend files in generated adapters.

- [ ] **Step 2: Implement read-only catalog projection.**

Use bounded file reads and the existing registry/skill paths. Do not patch generated adapters or create `app/skills`.

- [ ] **Step 3: Implement picker and composer insertion.**

Provide English/Vietnamese labels and risk/maturity badges; selection only changes a structured request.

- [ ] **Step 4: Run catalog, boundary and UI tests.**

Run the focused Rust/TypeScript tests plus `python -B -m unittest tests.governance.test_app_distribution_boundary -v`.

### Task 12: CI, packaging, visual/runtime verification and handoff

**Files:**
- Modify: `.github/workflows/ci.yml`, `.gitignore`, `app/README.md`
- Create: `app/src-tauri/tests/package_smoke.ps1`, `evidence/local/slice-1-verification.jsonl` (ignored)
- Modify: `docs/superpowers/specs/2026-09-09-ultragamestudio-parity-vertical-slice-design.md` only for observed evidence addendum

**Interfaces:**
- CI jobs trigger on `app/**`, `backend/**`, root Cargo manifests, and relevant workflow files.
- Packaging uses root `target/release` and never installs the produced package.
- Handoff records exact commands, exit codes, artifact hashes, visual observations, blocked live-provider/Unity evidence, restore manifest and next slice.

- [ ] **Step 1: Add locked frontend/Rust CI jobs.**

Run frontend `npm.cmd ci`, test, typecheck and build; Rust `cargo fmt --all -- --check`, `cargo test --workspace --locked`, and `cargo clippy --workspace --all-targets --all-features -- -D warnings` on Windows.

- [ ] **Step 2: Run the complete local ladder serially.**

Run app focused tests/build/package first, then the required KIT gates from `AGENTS.md` one at a time so temporary files do not race repository scanners.

- [ ] **Step 3: Produce and inspect the Windows package.**

Run `app/build.bat`, record the EXE/NSIS/MSI paths and SHA-256, launch only the built EXE with `app/run.bat`, and visually inspect English default, Vietnamese switch, Backend page, session shell, right pane and safe error states. Do not install the MSI/NSIS package.

- [ ] **Step 4: Run bounded local runtime fixtures.**

Use the fake Codex executable and loopback provider fixture only. Do not send a prompt to a real model, do not read credentials, and label real runtime acceptance `BLOCKED` if unavailable.

- [ ] **Step 5: Self-review and handoff.**

Check every Slice 1 acceptance criterion against an artifact or command result, run `git diff --check`, inspect unrelated changes, update the evidence ledger and report the next parity slice. Do not mark the overall product goal complete: later parity slices remain active.

## Execution notes

- Tasks 1-6 are backend/host contracts and can be reviewed independently from Tasks 7-11 UI work, but root workspace/schema files have one integrator owner.
- Do not start Task 8 until Task 6's typed bridge compiles.
- Do not start Task 9 until the locale/store tests pass.
- Do not claim real Codex/provider/Unity success from fixtures or browser preview.
- Commit commands may appear in worker checklists as review checkpoints, but none may be executed until the user separately authorizes commit.
