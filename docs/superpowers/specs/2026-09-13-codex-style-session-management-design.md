# Codex-Style Session Management Design

**Status:** Approved scope B, implementation authorized by HoaTV on 2026-09-13.

**Goal:** Make Game Studio sessions behave like durable Codex tasks instead of a static history list, including guarded permanent deletion.

## Product Contract

The session sidebar provides real, persisted actions from both a right-click context menu and an ellipsis menu:

- Rename
- Pin and unpin
- Mark unread and mark read
- Archive and unarchive
- Fork
- Delete permanently after archive

The sidebar groups sessions into `Pinned`, `Recent`, and `Archived`. Search covers all three groups. Archived sessions remain inspectable and can be restored, but cannot start a new turn until unarchived.

Out of scope for this slice:

- Project move or copy
- Session copy without runtime lineage
- Open in new window
- UI-only actions that do not cross the typed backend bridge

## Persistent Model

`SessionSnapshot` remains schema version 2 and gains backward-compatible fields with Serde defaults:

```rust
revision: u64
pinned_at: Option<String>
unread: bool
archived_at: Option<String>
forked_from_session_id: Option<String>
pending_fork_thread_id: Option<String>
```

Legacy snapshots load with revision `0`, no pin/archive/fork metadata, and `unread = false`. New sessions and forks start at revision `1`.

`pending_fork_thread_id` is durable backend-only state. It is never exposed through `SessionView`. It exists so a Codex fork created now can survive an app restart before its first prompt.

`SessionView` exposes every safe management field except `pending_fork_thread_id`.

## Typed Backend Commands

```rust
UpdateSessionRequest {
    session_id: String,
    expected_revision: u64,
    mutation: SessionMutation,
}

SessionMutation =
    Rename { title: String }
    SetPinned { pinned: bool }
    SetUnread { unread: bool }
    SetArchived { archived: bool }

ForkSessionRequest {
    source_session_id: String,
    expected_revision: u64,
}

DeleteSessionRequest {
    session_id: String,
    expected_revision: u64,
}
```

Each update applies exactly one bounded mutation. A revision mismatch fails closed with `session_conflict`. Rename uses the same 200-character and control-character limits as session creation. Archive rejects any session whose task status is active and non-terminal. Starting or continuing an archived session fails with `session_archived`.

Pin and unread state are independent from archive state. Archiving preserves pin metadata so unarchive restores the prior pin state. Management mutations increment only `revision`; they do not rewrite conversation recency in `updated_at`.

## Real Fork Semantics

All forks create a new idle session in the source project and runtime, clone the visible message history, record `forked_from_session_id`, and receive a derived title ending in ` (fork)`.

For `openai-compatible`, the cloned message history is the provider continuation context.

For `codex-cli`, fork requires a confirmed source `thread_id`. The new session stores it in `pending_fork_thread_id` while leaving its own `thread_id` empty. The first turn executes:

```text
codex exec --json --color never --sandbox workspace-write --approve-for-me -C <project-root> fork <source-thread-id> -
```

`resume_thread_id` and `fork_thread_id` are mutually exclusive. When Codex emits the new thread ID, the backend persists that ID as the fork's own `thread_id` and clears `pending_fork_thread_id` before later task events can be accepted. Startup rollback restores the pending fork metadata.

The app's existing root Codex discovery remains authoritative. On the verified 2026-09-13 machine snapshot, PATH resolves Codex CLI 0.147.0 without fork support, while the auto-discovered Codex Desktop executable is 0.153.4 and supports `codex exec fork`.

## Frontend Behavior

Each session row has a primary selection button and an ellipsis action trigger. Right-clicking anywhere on the row opens the same action menu. The menu labels and dialog/error copy exist in both `en-US` and `vi-VN`.

Rename opens a controlled dialog and updates the row only from the backend-returned `SessionView`. Pin, unread, archive, unarchive, and fork use the same typed command flow. Failed mutations do not leave optimistic state behind; the app refreshes durable sessions and shows a bounded session-management error.

Selecting an unread session immediately opens it, then persists `SetUnread { unread: false }`. If that persistence fails, the durable session list is reloaded and the failure is surfaced.

Fork selects the backend-created fork and navigates to the Sessions view. The first prompt in that session uses the pending fork contract rather than resume.

Permanent delete is disabled until a session is archived. It opens an explicit confirmation dialog, never performs an optimistic removal, and keeps a bounded retryable error in the dialog when deletion fails. Success removes the session, its projected messages, and locally owned task state from the renderer store. Failure reloads durable sessions before surfacing the existing bounded session-management error. A retry from the still-open dialog resolves the latest durable revision; the dialog closes if the session disappeared or is no longer archived.

## Ordering And Groups

- `Pinned`: unarchived sessions with `pinned_at`, newest pin first, then activity.
- `Recent`: unarchived, unpinned sessions, newest `updated_at` first.
- `Archived`: archived sessions, newest `archived_at` first, then activity.

Empty groups are omitted. If search has no match, the existing honest empty-search state is shown.

## Concurrency And Recovery

- Backend persistence occurs before returning any mutation, fork, or delete result.
- Revision conflicts never overwrite newer durable metadata.
- App restart reloads all management fields from session snapshots.
- Active session task recovery remains governed by the existing event log and interruption logic.
- No credentials, prompts, raw Codex config, or reasoning records are added to session metadata.

## Permanent Delete Semantics

Deletion is a backend-owned storage transaction, not a UI list operation:

- Only archived sessions in `Idle` or a terminal task status may be deleted.
- A stale `expected_revision` fails with `session_conflict`.
- Any scheduled task whose scope is `ScheduleScope::Session` for the target fails with `session_referenced`, regardless of schedule status.
- Persisted work packets do not contain a session reference, so there is no persistent work-packet reference to check in this schema.
- The allowed session directory layout is limited to `snapshot.json`, `results.json`, `events.jsonl`, `tool-receipts.jsonl`, `tool-recovery/*.manifest.json`, and `tool-recovery/*.previous.txt`.
- Unknown entries, reparse points, unsafe paths, excessive file counts, or excessive aggregate preimage bytes fail closed.
- The transaction captures bounded preimages for every allowed session projection and `sessions/index.json`, writes the index without the session, then atomically moves the whole session directory to `session-deletes/<session-id>` before removing its files and directories.
- Startup completes any allowlisted `session-deletes/<session-id>` quarantine that is absent from the durable index, so a process exit after the directory move cannot make backend startup rediscover a half-deleted session.
- Any storage error restores the captured files and index. A rollback failure is reported as `state_rollback_failed`.
- Empty session directories are not retained because session discovery treats directories as durable sessions.

## Mutation Safety Fallback

**Decision:** `REVIEWER_ACKNOWLEDGED_FALLBACK`

- Graph blocker: `.codegraph/` is absent at repository root; CodeGraph evidence remains `BLOCKED`.
- Named reviewer: HoaTV.
- Authoritative source owners: `backend/src/model.rs`, `backend/src/backend.rs`, `backend/src/runtime/mod.rs`, `backend/src/runtime/codex_cli.rs`, `app/src-tauri/src/lib.rs`, `app/src/types.ts`, `app/src/bridge.ts`, `app/src/studio/store.ts`, `app/src/App.tsx`, `app/src/components/AppShell.tsx`, `app/src/components/Sidebar.tsx`, `app/src/components/SessionList.tsx`, `app/src/i18n/en-US.ts`, `app/src/i18n/vi-VN.ts`, and `app/src/styles.css`.
- Known consumers: Rust storage/recovery and session tests, Tauri typed command registration, renderer bridge tests, store projections, scheduled-task session selection, AppShell, and SessionList tests.
- Generated authority: `NOT_APPLICABLE`; no generated adapters, packs, or mirrored skill resources are in scope.
- Focused verification: backend session tests, Codex CLI adapter tests, Tauri shell tests, SessionList/AppShell/store/bridge/i18n frontend tests.
- Residual risk: live fork acceptance depends on a discovered Codex CLI version that implements `exec fork`; source and fixture verification cannot prove authenticated model execution.

## Acceptance Criteria

1. Legacy session snapshots load with safe defaults.
2. Rename, pin, unread/read, archive/unarchive survive backend restart.
3. Stale revisions fail without overwriting current state.
4. Active sessions cannot be archived; archived sessions cannot run turns.
5. Codex fork emits exact bounded argv, never combines resume and fork, and binds the newly emitted thread ID.
6. Provider forks preserve message history without pretending to have Codex thread lineage.
7. Sidebar grouping, menus, rename dialog, unread indicator, archive view, error recovery, and EN/VI copy have frontend tests.
8. Focused suites, full frontend/Rust suites, repository local gates, package smoke, and a bounded isolated launch are run before completion is claimed.
9. Permanent delete requires archive plus explicit confirmation and removes every supported local session artifact and index entry across restart.
10. Stale revision, active status, scheduled-task reference, unknown storage entries, and injected storage failure preserve the original session state.
