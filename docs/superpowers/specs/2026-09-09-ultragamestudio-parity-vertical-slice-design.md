# Game Studio Desktop: UltraGameStudio Parity Program and Vertical Slice 1 Design

**Status:** Approved for planning and implementation  
**Date:** 2026-09-09  
**Repository:** `GameStudio-CodexKIT` repository root  
**Branch snapshot:** `dev/app` at `9240f8bf6ab0316a776f68641618079f84cbdb05`  
**User approval:** The user selected the recommended parity architecture and delegated subsequent design approvals to the recommended option.  
**Commit policy:** Ask. This design does not authorize commit, push, publish, release, credential disclosure, service control, database mutation, or destructive cleanup.

## 1. Outcome

Build a Windows-first Game Studio desktop application that matches the useful information architecture and working rhythm of UltraGameStudio while retaining GameStudio-CodexKIT's stronger evidence, mutation, provenance, and credential boundaries.

The completed product must eventually provide:

1. A three-region workspace with sessions and studio tools on the left, AI work in the center, project files and results on the right, and runtime status at the bottom.
2. Real local agent sessions, initially through Codex CLI and an OpenAI-compatible provider adapter, with Hermes Agent added through the same runtime contract.
3. Project files, session changes, command results, test evidence, cancellation, retry, recovery, history, scheduling, expert roles, canonical KIT skills, and asset-generation workflows.
4. English as the canonical and default UI language, with complete Vietnamese support.
5. A visible Backend page immediately after Settings in the left navigation.
6. Reusable backend code at repository root `backend/`, not embedded in the React tree or duplicated across desktop commands.

This document defines the full parity direction and the first production vertical slice. Later slices remain part of the product goal and must not be presented as completed by finishing Slice 1.

## 2. Reference and provenance

The pinned upstream reference is:

- Repository: `https://github.com/wellingfeng/UltraGameStudio`
- Commit: `6ec4cf7d3775ba4663534238e431296b37b6c446`
- Observed application version: `0.5.16`
- License: MIT, copyright 2026 wellingfeng

Slice 1 uses upstream as a feature and interaction reference. It does not wholesale vendor the upstream application. The following upstream areas define parity targets:

| Upstream path | Referenced behavior | Slice 1 treatment |
| --- | --- | --- |
| `app/src/App.tsx` | Sidebar, AI Dock, project tree, status bar composition | Reimplemented |
| `app/src/panels/Sidebar.tsx` | Projects, sessions, history, studio navigation | Reimplemented and simplified |
| `app/src/panels/AIDock.tsx` | Chat composer, streaming, attachments, tool activity | Reimplemented behind a smaller contract |
| `app/src/panels/ProjectFileTree.tsx` | File tree, session changes and result inspection | Reimplemented with stricter path controls |
| `app/src/components/StatusBar.tsx` | Runtime and session status | Reimplemented |
| `app/src/store/types.ts` and `app/src/store/useStore.ts` | Session and message state vocabulary | Adapted conceptually, not copied |
| `app/src/lib/i18n.ts` | Runtime locale selection | Replaced with English-first `en-US` and complete `vi-VN` catalogs |
| `app/src/lib/gameSkill*.ts` | Skill picker and slash-command ideas | Replaced by a read-only projection of canonical KIT skills |
| `app/src/lib/backgroundJobs.ts` and scheduling components | Background and scheduled work | Deferred to a later slice |

Every upstream-derived implementation file must be recorded in `app/UPSTREAM_PROVENANCE.json` with upstream path, commit, use mode (`reference`, `adapted`, or `copied`), and a short note. If any substantial source is copied, `app/THIRD_PARTY_NOTICES.md` must include the complete upstream MIT notice. Generated or minified upstream output is never copied.

## 3. Product identity and visual system

- Product name: **Game Studio**.
- Repository and workflow identity: **GameStudio-CodexKIT**.
- Do not reuse UltraGameStudio's name, logo, storage keys, or user-facing brand.
- Preserve the upstream three-region information architecture and dense developer-tool rhythm.
- Keep the existing Fluent UI dependency as the accessible component system. Custom semantic CSS tokens reproduce the dark neutral workspace and restrained teal accent without importing upstream Tailwind implementation details.
- Use one icon family, the existing Fluent icon package.
- Desktop target is 1180 x 760 with minimum 860 x 600. At reduced widths, the right pane becomes a drawer, followed by a collapsible left rail. Essential task controls remain available.
- All loading, empty, running, waiting, failed, cancelled, and completed states have explicit UI.

The frontend design skill used during discovery explicitly excludes dense product UI. Therefore its landing-page layout rules are not the product framework. Only its general accessibility, contrast, reduced-motion, state-completeness, and anti-placeholder discipline apply. Fluent UI remains the canonical UI foundation.

## 4. Information architecture

### 4.1 Left sidebar

Order:

1. Game Studio brand and active project selector
2. New Task
3. Session search and history
4. Expert Roles
5. Scheduled Tasks
6. Settings
7. Backend

`Backend` is a user-facing runtime-health and policy page. It shows adapter readiness, active task count, queue state, policy mode, storage health, and safe diagnostics. It never renders raw secrets, environment variables, unredacted command output, or arbitrary filesystem paths outside the selected project.

### 4.2 Center AI Dock

The center is the primary work surface:

- Session title, project identity, selected runtime and selected locale
- User, assistant, system and tool-event messages
- Streamed assistant deltas grouped into one stable message
- Tool activity with command, file and test evidence summaries
- Waiting-input or blocked cards when the runtime needs a decision
- Composer with text, file mentions, attachments, runtime selection and send/cancel action
- `/skills` opens the canonical KIT skill picker

### 4.3 Right context pane

Tabs:

- **Files:** bounded project tree and safe text preview
- **Changes:** baseline-aware changed-file list and unified diff
- **Results:** commands, exit codes, test summaries and produced artifact paths

The pane must distinguish pre-existing changes from changes first observed during the session. It never claims that a session owns an overlapping dirty file without stronger evidence.

### 4.4 Status bar

Always visible:

- Active runtime and health
- Task state
- Selected project or no-project state
- Safety mode
- Changed-file count
- UI locale selector (`English`, `Tiếng Việt`)

## 5. Repository and process architecture

Use a root virtual Cargo workspace:

```text
GameStudio-CodexKIT/
  Cargo.toml                   # virtual workspace
  Cargo.lock                   # one Rust lockfile
  backend/
    Cargo.toml                 # reusable game-studio-backend crate
    src/
      lib.rs
      error.rs
      model.rs
      policy.rs
      storage.rs
      task.rs
      runtime/
        mod.rs
        codex_cli.rs
        provider.rs
      workspace/
        mod.rs
        files.rs
        changes.rs
  app/
    src/                       # React UI
    src-tauri/
      Cargo.toml               # Tauri host depends on ../../backend
      src/
        main.rs
        lib.rs                 # window lifecycle, state wiring and typed IPC only
      tauri.conf.json
```

The root workspace contains `backend` and `app/src-tauri`. Cargo output moves to root `target/`; app scripts, documentation and artifact checks must use the new locations. Root `target/` remains ignored. `app/src-tauri/Cargo.lock` is replaced by the root lockfile only after the new workspace builds successfully and the old lockfile is preserved in the implementation backup manifest.

`backend/` is application source, not a canonical skill or plugin export. The distribution-boundary governance test must prove that both `app/` and `backend/` are absent from generated Codex and Hermes adapters.

## 6. Backend responsibilities

### 6.1 Tauri host

`app/src-tauri` owns only:

- Tauri startup and window lifecycle
- App-data path resolution
- Managed backend handle
- Strongly typed command registration
- Delivery of normalized backend events to the current window

It must not contain provider protocols, task orchestration, command policy, storage schemas, project validation, file traversal, or diff logic.

### 6.2 Root backend crate

`game-studio-backend` owns:

- Workspace schema and atomic migration
- Session and message persistence
- Runtime adapter selection and lifecycle
- Codex process management
- OpenAI-compatible streaming
- Action-policy classification
- Project-path validation and confinement
- Bounded file tree and text preview
- Baseline-aware change collection
- Normalized task events and evidence records

The crate exposes typed Rust APIs. It does not depend on Tauri, React, browser APIs, or Fluent UI.

The backend is an in-process Rust library linked into the desktop executable, not a service or sidecar. Migration occurs in two verified stages inside the same crate: first move the existing `state`, `project`, `network`, `provider`, and `mcp` modules without changing their public behavior; then add the focused `task`, `runtime`, `policy`, `storage`, and `workspace` modules required by Slice 1. Do not split these coupled foundation modules into separate crates in this slice.

## 7. Runtime contract

### 7.1 State machine

```text
idle -> queued -> running
running -> waiting_input -> running
running -> waiting_approval -> running
running -> completed
running -> failed
running -> cancelled
waiting_input -> cancelled
waiting_approval -> cancelled
```

Invalid transitions are rejected and persisted as safe internal errors. A terminal task cannot accept more stream events. A cancelled task cannot later become completed because of a late process or network response.

### 7.2 Normalized task events

Every event contains `schemaVersion`, `taskId`, `sessionId`, monotonically increasing `sequence`, UTC `timestamp`, `runtime`, and one tagged payload.

Required payload kinds:

- `task_started`
- `assistant_delta`
- `assistant_message`
- `tool_started`
- `tool_finished`
- `approval_requested`
- `user_input_requested`
- `file_change_observed`
- `command_result`
- `runtime_warning`
- `task_completed`
- `task_failed`
- `task_cancelled`

The UI consumes only normalized events. It never parses Codex JSONL or provider SSE directly.

### 7.3 Codex CLI adapter

Current verified local snapshot: `codex-cli 0.147.0` supports non-interactive `codex exec --json`, project root selection, `workspace-write` sandboxing, `--approve-for-me`, and session resume.

Slice 1 behavior:

- Locate `codex` through the inherited executable search path. Do not inspect credential files or copy login material.
- Run in the selected canonical project root.
- Send prompts over stdin, not interpolated shell strings.
- Use JSONL output with color disabled.
- Use `workspace-write` plus automatic approval review. Never pass `--dangerously-bypass-approvals-and-sandbox`.
- Parse bounded UTF-8 lines and map recognized events into `TaskEvent`.
- Persist the reported Codex thread identifier for later turns.
- Cancellation terminates the full child process tree on Windows and marks the task cancelled before accepting any late output.
- Actions rejected by Codex sandbox or approval review become `BLOCKED` runtime warnings. Slice 1 does not offer an unsafe bypass button.

The app's visible action policy still classifies evidence and app-owned operations. Codex's own sandbox remains an independent defense layer.

### 7.4 OpenAI-compatible provider adapter

Slice 1 behavior:

- Reuse the existing HTTPS or explicit-loopback HTTP endpoint policy.
- Stream chat completions through bounded SSE parsing.
- Keep credentials session-only. Do not persist them in workspace, session, browser or ordinary log files.
- Support multi-turn text chat and cancellation.
- Advertise tool execution as unavailable in Slice 1. Tool calls are recorded as blocked capability events and are not executed.
- Never forward a credential across redirects or ambient loopback proxies.

Provider-owned file tools arrive in a later governed tool-broker slice. Codex CLI is the first runtime that can perform project development work.

### 7.5 Hermes adapter

Hermes is not implemented in Slice 1, but the `RuntimeAdapter` interface and persisted runtime discriminator reserve `hermes`. No Hermes-specific state may leak into shared session models.

## 8. Action policy

Default mode: `governed_developer`.

Automatically allowed inside the selected project:

- Bounded file reads and listings
- Source edits performed by the sandboxed Codex runtime
- Compilation, formatting, linting and tests
- Creation of task-local evidence

Always denied or separately confirmed outside Slice 1:

- Recursive deletion or broad moves
- Credentials, secret files or environment dumps
- Database mutation
- Service installation or control
- Unity scene, asset, prefab or project mutation through MCP
- Commit, push, publish, deploy or release
- Paths escaping the selected project
- `danger-full-access` or approval-bypass flags

The renderer receives no generic shell, filesystem or HTTP command. Every IPC command maps to one bounded backend operation.

## 9. Persistence and migration

Existing schema version 1 data must survive.

Schema version 2 adds:

- `settings.locale`, default `en-US`
- `settings.safetyMode`, default `governed_developer`
- `settings.defaultRuntime`, default `codex-cli`
- Session index metadata
- Provider capability metadata without credentials

Storage layout under the Tauri app-data directory:

```text
workspace.json
sessions/index.json
sessions/<session-id>/events.jsonl
sessions/<session-id>/snapshot.json
sessions/<session-id>/results.json
```

Rules:

- Migrate through an explicit v1-to-v2 function.
- Validate before replacement.
- Write atomically under the existing single-writer lock.
- Preserve a failed or corrupt source unchanged and surface a safe error.
- Bound event, message, file, and total session sizes.
- Do not put raw provider responses, raw environment data, or credentials in persistent files.

## 10. Project files and change evidence

- Canonicalize the registered project root on the backend.
- Reject UNC, network, relative, reparse, symlink-escape and control-character paths.
- Ignore `.git`, `node_modules`, `target`, build output and app-specific secret paths by default.
- Bound tree depth, entry count, preview byte count and diff byte count.
- Preview UTF-8 text only in Slice 1; binary files show metadata and an unsupported preview state.
- Capture a Git baseline before the first task turn.
- After each terminal or meaningful task boundary, compare status and diff against the baseline.
- Mark files already dirty at baseline as `preExisting`.
- Store command exit code and observed artifact path for evidence; compilation success is not presented as regression proof.

## 11. Skills and expert-role integration

Canonical workflows remain under root `skills/`. The app must not copy UltraGameStudio's skill registry or create a second hand-maintained skill tree.

Slice 1 provides a read-only catalog projection:

- Backend reads allowed metadata from the KIT registry and canonical skill frontmatter.
- `/skills` and the composer skill picker show localized name, purpose, risk and maturity.
- Selecting a skill adds a structured skill reference to the task request; it does not duplicate the full skill text into frontend state.
- Repository-local maintenance skills remain hidden from distributed game-project mode.
- Internal IDs remain absent from generated adapters and consumer projects.

Expert-role management, dynamic teams and visual workflow editing are later slices built on this catalog boundary.

## 12. Internationalization

- Supported locales in Slice 1: `en-US`, `vi-VN`.
- Default locale: `en-US`.
- English is the canonical key set.
- Vietnamese must contain every English key. Build and test fail on missing or extra keys.
- No user-visible application string is hard-coded in a React component or backend response mapping.
- Persist the UI locale globally and the requested assistant-response language per session.
- Dates, counts and relative times use `Intl` with the selected locale.
- Technical tokens, paths, code, commands, hashes, evidence labels and provider/model names remain verbatim.
- Runtime errors carry stable codes; the frontend localizes the safe presentation.

## 13. Error and recovery behavior

- Startup failure preserves the previous data and displays a retryable error surface.
- Missing Codex CLI shows `Unavailable`, install guidance and a disabled send action for that runtime.
- Invalid or unauthenticated Codex produces a redacted health result, not an attempted credential repair.
- Provider errors distinguish invalid configuration, authentication, rate limit, timeout, malformed stream and cancellation without echoing response bodies or secrets.
- A crashed runtime leaves a recoverable failed session with the last committed event sequence.
- Relaunch marks orphaned `running` tasks as `interrupted`, never completed.
- The user can retry as a new task attempt while preserving prior evidence.
- Late events after cancellation, runtime switch, project switch or unmount are ignored by generation token and task identity.

## 14. Slice 1 frontend components

Required components:

- `AppShell`
- `Sidebar`
- `ProjectSelector`
- `SessionList`
- `AIDock`
- `MessageTimeline`
- `ToolActivityCard`
- `Composer`
- `RuntimeSelector`
- `ProjectContextPane`
- `ProjectFileTree`
- `SessionChanges`
- `SessionResults`
- `StatusBar`
- `SettingsPanel`
- `BackendPanel`
- `LocaleSelector`

State is separated into focused stores or reducers for workspace, session/task, UI layout and settings. One giant upstream-style store or multi-thousand-line panel is not copied.

## 15. Slice 1 IPC surface

Required commands:

- `load_workspace`
- `save_provider`
- `add_idea`
- `register_project`
- `probe_provider`
- `probe_mcp`
- `list_runtimes`
- `list_skill_catalog`
- `create_session`
- `list_sessions`
- `start_task`
- `cancel_task`
- `send_session_turn`
- `list_project_files`
- `read_project_file`
- `get_session_changes`
- `get_session_results`

Required Tauri event channel:

- `game-studio://task-event`

Each command has a typed request and response. Unknown fields are rejected at the Rust boundary. IDs and sequence numbers are validated. No generic `execute`, `read_path`, `write_path`, `fetch_url`, or equivalent escape hatch is exposed.

## 16. Verification strategy

### Frontend

- English renders by default.
- Switching to Vietnamese translates every visible shell and state label and persists after reload.
- Three-region layout, narrow-window drawer behavior and keyboard navigation.
- Session creation, streaming merge, cancellation, runtime switching and stale-event rejection.
- Backend appears after Settings.
- File, Changes and Results tabs reflect typed data without parsing raw runtime output.
- Empty, loading, running, waiting, failed, cancelled and completed states.

### Backend

- v1-to-v2 state migration and corrupt-state preservation.
- Task state transition table and monotonic sequence enforcement.
- Codex stub executable emits representative JSONL, malformed lines, oversize lines, delayed output, nonzero exit and cancellation.
- Provider fake server emits SSE chunks, malformed events, 401, 429, timeout, redirect and cancellation.
- Process arguments use direct argv and prompt stdin; no command-shell interpolation.
- Windows process-tree cancellation.
- Project confinement, reparse/symlink escape, ignored directories, entry/byte limits and binary preview.
- Dirty-baseline classification and bounded diff output.
- Secret redaction and persistent-file scans.

### Integration and runtime

- Existing frontend, Rust and governance tests remain green except independently documented pre-existing failures.
- A source-matched Windows package is produced.
- `build.bat` and `run.bat` resolve root-workspace artifact locations correctly.
- Native UI is visually inspected in English and Vietnamese.
- A bounded Codex CLI smoke uses a disposable fixture or read-only task before any test against the live checkout.
- Real provider testing is optional unless the user supplies a session credential; lack of a credential is `BLOCKED`, never PASS.
- Full repository gates from `AGENTS.md` run after focused tests.

## 17. Slice 1 acceptance criteria

Slice 1 is complete only when all of the following are evidenced:

1. The packaged app opens into the approved three-region shell with English default.
2. Vietnamese can be selected and all visible Slice 1 strings switch without fallback leakage.
3. Backend is visible immediately after Settings and reports safe runtime health.
4. Backend logic resides under root `backend/`; `app/src-tauri` is a thin host.
5. A user can register a project, create a session, choose Codex CLI, send a turn, observe normalized streaming events, cancel safely and reopen history.
6. The provider runtime can stream a real or fake-server multi-turn chat using session-only credentials; it cannot execute returned tools.
7. Files, Changes and Results show bounded project context and baseline-aware evidence.
8. `/skills` exposes the canonical KIT catalog without duplicating skills.
9. No dangerous bypass, generic shell IPC, credential persistence, Unity mutation, commit, push or publish path is introduced.
10. Focused tests, frontend build, Rust workspace tests, package build, distribution-boundary test and applicable repository gates have recorded exit codes.
11. Upstream provenance is complete and any copied MIT source has its required notice.

## 18. Later parity slices

The remaining product goal proceeds in this order after Slice 1:

1. Provider tool broker with governed file and command tools
2. Hermes Agent runtime adapter
3. Full Settings ecosystem, profiles, models, MCP catalog and keyboard shortcuts
4. Expert roles, team composition, dynamic `/studio` workflow and task ledger
5. Scheduled tasks, background jobs, workspace locks and recovery
6. Image, sprite, audio, speech, video, mesh and ComfyUI generation workflows
7. Remote workspaces, worktrees, notifications, downloads and packaging polish
8. Full parity audit against the pinned upstream feature inventory, followed by a deliberate upstream-refresh decision

Each slice receives its own focused acceptance and evidence. Finishing a later slice cannot retroactively turn missing evidence in an earlier slice into PASS.

## 19. Implementation safety and restore plan

Before implementation:

- Record a manifest of existing untracked `app/` and design files with hashes.
- Treat `app/`, new root Rust workspace files, `backend/`, the new spec/plan, `.gitignore`, and the app/backend distribution-boundary test as the only owned paths.
- Do not edit canonical `skills/`, registries, generated adapters, `.research/`, external repositories or unrelated dirty files unless a failing acceptance criterion proves a separately reviewed need.
- Use one writer per file.
- Keep an ignored evidence ledger under `evidence/local/` with commands, exit codes and changed paths.

Restore is file-scoped: remove newly created Slice 1 paths and restore modified app files from the pre-implementation backup manifest. Do not use `git reset`, `git checkout`, or repository-wide cleanup.

## 20. Slice 1 verification addendum (2026-09-09)

The approved source layout is now explicit and verified: reusable backend code is
owned by the repository-root `backend/` crate, while `app/src-tauri/` remains a
thin native host. No `app/backend/` directory is present. The visible navigation
order remains `Sessions → Expert Roles → Scheduled Tasks → Settings → Backend`.

Fresh local verification recorded in `evidence/local/slice-1-verification.jsonl`:

- Frontend: 17 files / 106 tests, typecheck, production build, and 187-key
  English/Vietnamese parity all passed.
- Rust: workspace tests passed (191 test cases), format check passed, and strict
  Clippy passed.
- Repository gates: the 1,013-test Python suite completed OK with 9 skips; sync, validation,
  routing (328/328), secret scan (0 findings), policy, collision (10/10), doctor,
  and diff checks passed.
- Packaging: the recorded release build produced the EXE, NSIS, and MSI; the
  read-only package smoke reported three artifacts and did not execute or install
  any package. A later build-script rerun was `BLOCKED` by Windows file locking
  because the user-visible executable was intentionally left open; see the
  evidence ledger for the exact exit and recovery action.
- Runtime process: the built `Game Studio` executable was observed responding.

Evidence limits remain explicit: the current continuation could not obtain a
fresh accessibility-tree observation because the CUA auth token was unavailable;
populated native project/session panes, screen-reader behavior, real provider
calls, hosted CI, and Unity runtime evidence remain `BLOCKED`. Fixture-backed
Codex/provider tests do not claim live-service acceptance. Later parity slices
remain open.
