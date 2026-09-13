# Codex-Style Session Management Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver persistent Codex-style rename, pin, unread, archive, and real fork behavior across backend, Tauri, bridge, store, and sidebar UX.

**Architecture:** Extend the existing session snapshot as the single durable authority, expose optimistic-concurrency commands through the typed Tauri bridge, and render backend-returned session views in grouped sidebar projections. Codex fork is a runtime operation backed by `codex exec fork`, not a copied UI transcript.

**Tech Stack:** Rust 2021, Serde JSON persistence, Tauri 2, React 18, TypeScript, Fluent UI 9, Vitest, Rust integration tests.

**Spec:** `docs/superpowers/specs/2026-09-13-codex-style-session-management-design.md`

## Global Constraints

- Preserve the dirty `dev/app` worktree and all unrelated tracked/untracked changes.
- Never mutate `.research/`, generated adapters, packs, or `skills/*/scripts/`.
- CodeGraph is absent; retain `BLOCKED` graph evidence and the HoaTV reviewer fallback from the spec.
- Create a pre-change backup and mutation manifest before production source edits.
- Use TDD: observe focused RED before implementation and fresh GREEN after implementation.
- Do not implement Project, Copy, or Open in new window actions.
- Do not commit or push; repository `commit_policy` is `ask`.

---

### Task 1: Freeze Mutation Scope And Recovery

**Files:**
- Create: `evidence/local/session-management-20260913/report-only.json`
- Create: `evidence/local/session-management-20260913/mutation-manifest.json`
- Create: `evidence/local/session-management-20260913/backups/**`

**Interfaces:**
- Consumes: approved design and repository identity checks.
- Produces: exact owned-path list, before hashes, backup paths, restore actions, reviewer fallback, and verification commands.

- [x] Record every existing source/test target and every new file target in report-only output.
- [x] Copy existing targets to the backup root without changing source files.
- [x] Hash source and backup copies and write deterministic restore instructions.
- [x] Verify every target resolves below `<repository-root>` and no `.research/` path appears.

### Task 2: Add Persistent Session Management Contract

**Files:**
- Modify: `backend/src/model.rs`
- Modify: `backend/src/backend.rs`
- Create: `backend/tests/session_management.rs`
- Modify: Rust fixtures containing `SessionSnapshot` literals only as required for the new fields.

**Interfaces:**
- Produces: `SessionMutation`, `UpdateSessionRequest`, `ForkSessionRequest`, expanded `SessionView`, `update_session`, and `fork_session`.
- Consumes: `Core::persist`, existing storage bundle, session status rules, and project validation.

- [x] Write a failing legacy JSON test that expects default revision/pin/unread/archive/fork fields.
- [x] Run `cargo test -p game-studio-backend --test session_management legacy_snapshot_defaults -- --exact` and confirm RED for missing contract.
- [x] Add Serde-defaulted snapshot fields and update compile-required fixtures.
- [x] Run the legacy test and confirm GREEN.
- [x] Write failing tests for persisted rename/pin/unread/archive/unarchive and restart recovery.
- [x] Write failing tests for stale revision rejection, active archive rejection, archived turn rejection, and source lineage on fork.
- [x] Implement one-mutation updates, revision increments, persistence rollback, archive guards, fork creation, and deterministic list ordering.
- [x] Run `cargo test -p game-studio-backend --test session_management` and confirm GREEN.

### Task 3: Execute Real Codex Fork

**Files:**
- Modify: `backend/src/runtime/mod.rs`
- Modify: `backend/src/runtime/codex_cli.rs`
- Modify: `backend/src/backend.rs`
- Modify: `backend/tests/codex_cli.rs`
- Modify: `backend/tests/fixtures/codex.cmd` only if argument capture needs no new capability; otherwise preserve it.

**Interfaces:**
- Produces: `RuntimeRequest::fork_thread_id`, exact fork argv, mutual-exclusion validation, and post-fork thread binding.
- Consumes: `SessionSnapshot::pending_fork_thread_id`, `ThreadSink`, root Codex executable discovery, and startup rollback.

- [x] Add `fork_thread_id: None` to existing request fixtures.
- [x] Write a failing exact-argv test for `fork <thread-id> -`.
- [x] Write a failing validation test for resume plus fork and unsafe fork IDs.
- [x] Run focused Codex adapter tests and confirm RED for missing fork behavior.
- [x] Implement mutually exclusive resume/fork validation and fork argv construction.
- [x] Route the fork's first backend turn through `fork_thread_id` even when the selected session uses `send_session_turn`.
- [x] Persist the new thread ID and clear pending fork state in one backend lock/persist transaction.
- [x] Run `cargo test -p game-studio-backend --test codex_cli` and focused backend fork tests; confirm GREEN.

### Task 4: Expose Typed Tauri And Renderer Bridge Commands

**Files:**
- Modify: `app/src-tauri/src/lib.rs`
- Modify: `app/src-tauri/tests/shell.rs`
- Modify: `app/src/types.ts`
- Modify: `app/src/bridge.ts`
- Modify: `app/src/bridge.test.ts`

**Interfaces:**
- Produces: `StudioBridge.updateSession(request)` and `StudioBridge.forkSession(request)` returning `SessionView`.
- Consumes: backend `UpdateSessionRequest`, `ForkSessionRequest`, and `SessionView`.

- [x] Write failing shell registration assertions for `update_session` and `fork_session`.
- [x] Write failing renderer bridge assertions for exact Tauri command names and payload shapes.
- [x] Run focused Rust and Vitest files and confirm RED.
- [x] Register the exclusive Tauri commands and add strict TypeScript request/mutation types.
- [x] Implement native invocations; preview mode remains explicitly unavailable.
- [x] Run focused bridge and shell tests and confirm GREEN.

### Task 5: Keep Store Projections Durable And Conflict-Safe

**Files:**
- Modify: `app/src/studio/store.ts`
- Modify: `app/src/studio/store.test.ts`
- Modify: `app/src/App.tsx`
- Modify: `app/src/App.test.tsx`

**Interfaces:**
- Produces: `session_replaced` state action, typed session mutation handlers, selection-to-read persistence, durable refresh on failure, and fork selection.
- Consumes: typed bridge commands and backend-returned `SessionView`.

- [x] Write failing reducer tests for replacing one session without losing messages/task ownership and selecting a fork.
- [x] Write failing App tests for mark-read-on-select, mutation failure refresh, and fork selection.
- [x] Run the focused tests and confirm RED.
- [x] Implement backend-result replacement with no uncontrolled optimistic metadata.
- [x] Implement bounded management error state and refresh-on-failure.
- [x] Make unread selection persist read state while navigation remains responsive.
- [x] Run store/App focused tests and confirm GREEN.

### Task 6: Build Codex-Style Grouped Sidebar UX

**Files:**
- Modify: `app/src/components/SessionList.tsx`
- Modify: `app/src/components/SessionList.test.tsx`
- Modify: `app/src/components/Sidebar.tsx`
- Modify: `app/src/components/AppShell.tsx`
- Modify: `app/src/components/AppShell.test.tsx`
- Modify: `app/src/i18n/en-US.ts`
- Modify: `app/src/i18n/vi-VN.ts`
- Modify: `app/src/i18n/i18n.test.ts`
- Modify: `app/src/styles.css`

**Interfaces:**
- Produces: grouped Pinned/Recent/Archived rendering, right-click and ellipsis menus, rename dialog, unread indicator, and localized error surface.
- Consumes: App management callbacks and expanded `SessionView`.

- [x] Write failing tests for group ordering and omission of empty groups.
- [x] Write failing interaction tests for ellipsis and right-click opening the same actions.
- [x] Write failing tests for rename validation, pin/unpin, unread/read, archive/unarchive, fork callback, and EN/VI labels.
- [x] Run focused component/i18n tests and confirm RED.
- [x] Implement the accessible menu/dialog UI and session group projection.
- [x] Add intentional compact sidebar styling for active, unread, pinned, archived, menu, and rename states.
- [x] Run SessionList/AppShell/i18n tests and confirm GREEN.

### Task 7: Verify Integration And Restore Contract

**Files:**
- Update: `evidence/local/session-management-20260913/mutation-manifest.json`
- Create: `evidence/local/session-management-20260913/verification.json`

**Interfaces:**
- Consumes: all completed tasks and declared acceptance criteria.
- Produces: fresh command/exit-code evidence, after hashes, restore verification, package artifact path, and honest blockers.

- [x] Run focused frontend tests for bridge/store/App/SessionList/AppShell/i18n.
- [x] Run `npm test -- --run` and `npm run build` from `app/`.
- [x] Run `cargo fmt --all -- --check`, `cargo test --workspace --locked`, and Clippy with warnings denied.
- [x] Run every Local Gate from `AGENTS.md`.
- [x] Run lifecycle audits and preserve legitimate `BLOCKED` results.
- [x] Build/package through the maintained Windows entrypoint. If PID 19616 still locks the canonical target, use an isolated `CARGO_TARGET_DIR`; do not stop the process.
- [x] Launch the isolated package with `GAME_STUDIO_APP_DATA_DIR` pointed at a disposable absolute directory, perform bounded startup smoke, then stop only the process started by this task.
- [x] Verify a fixture restore reproduces original hashes and write exact real restore commands without executing them against the working tree.
- [x] Re-read the spec acceptance criteria and record `Verified`, `Snapshot`, `Unverified`, and `BLOCKED` results without converting unavailable live model execution into PASS.
