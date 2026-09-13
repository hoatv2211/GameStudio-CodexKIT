# Game Studio Provider Tool Broker Design

**Status:** Approved for implementation  
**Date:** 2026-09-09  
**Repository:** repository root  
**Branch snapshot:** `dev/app` at `9240f8bf6ab0316a776f68641618079f84cbdb05`  
**User approval:** The user delegated design approval to the recommended option and reconfirmed that reusable backend code belongs in repository-root `backend/`, never `app/backend/`.  
**Commit policy:** Ask. This design does not authorize commit, push, publish, provider credentials, service control, database mutation, or destructive cleanup.

## 1. Outcome

Add the first governed provider-tool vertical slice to Game Studio. An OpenAI-compatible provider may request bounded project file and validation operations, but provider output is never authority. Repository-root `backend/` validates, plans, approves, executes, records, and returns each tool result through typed contracts.

The slice is complete only when a fake provider can perform a multi-round conversation containing tool calls, a user can approve or deny sensitive calls in the AI Dock, and all side effects remain confined, bounded, cancellable, recoverable, and auditable.

## 2. Pinned upstream reference

Reference remains UltraGameStudio commit `6ec4cf7d3775ba4663534238e431296b37b6c446`, version `0.5.16`, MIT.

Observed upstream behavior:

- direct Anthropic and OpenAI-compatible adapters are text/image chat paths, not an in-app provider tool broker;
- agent CLI events are projected into expandable tool cards and history;
- useful UI concepts include args, result, diff, duration, truncation, nested activity, and a confirm/cancel rhythm;
- upstream permission modes and sentinel-backed history are not security or audit authorities and are not copied.

Relevant reference paths include `app/src/components/ai/ToolCard.tsx`, `app/src/components/ai/lib/toolEvent.ts`, `app/src/components/ai/lib/segmenter.ts`, `app/src/core/interaction.ts`, `app/src/lib/anthropic.ts`, and `app/src/lib/modelGateway/adapters/openaiCompatible.ts`.

Implementation is independent. Any implementation file materially adapted from the reference must be added to `app/UPSTREAM_PROVENANCE.json`. No upstream source or asset is copied by this design.

## 3. Trust boundaries

1. The provider may propose only a tool name and JSON arguments.
2. The renderer may submit only an approval identifier, task identifier, immutable plan digest, and `approve` or `deny`.
3. The Tauri host forwards typed requests and events only.
4. The root backend owns tool schemas, policy, path validation, approval state, process construction, execution, persistence, and recovery.
5. Provider credentials remain request-only and never enter tool plans, subprocess environments, events, receipts, recovery files, logs, or persisted session data.

There is no generic `execute`, shell, `read_path`, `write_path`, `fetch_url`, or equivalent IPC escape hatch.

## 4. Provider-facing tool catalog

The catalog is closed to four tools.

### 4.1 `list_project_files`

Arguments: optional bounded `prefix` and optional `depth` within backend limits.

- Auto-allowed for the active registered project.
- Returns deterministic relative paths and safe metadata only.
- Reuses ignored/secret filtering, project-root revalidation, and reparse rejection.
- Never returns absolute paths or file contents.

### 4.2 `read_project_text`

Arguments: exact project-relative `path`.

- Requires one-shot approval because project content will be sent to a remote provider.
- UTF-8 regular files only, maximum 256 KiB.
- Secret-classified, ignored, VCS-internal, binary, missing, traversal, absolute, UNC, device, ADS, symlink, junction, and reparse targets are denied.
- The approval preview shows the normalized relative path and byte count, not the contents.

### 4.3 `write_project_text`

Arguments: exact project-relative `path`, bounded UTF-8 `content`, and exactly one concurrency guard:

- `expectedSha256` for replacing an existing file; or
- `createOnly: true` for creating a missing file under an existing validated parent.

Rules:

- Always requires one-shot approval.
- The approval preview contains a bounded unified diff and target path.
- Approval binds the normalized arguments, target preimage, project root identity, task, session, expiry, and SHA-256 plan digest.
- The backend creates a task-local recovery copy and manifest before replacement.
- Immediately before replacement it revalidates root, ancestors, target type, and expected hash.
- It writes a same-directory temporary file, flushes it, atomically replaces the target, and verifies the post-write hash.
- Hash drift, cancellation, expiry, persistence failure, or validation failure causes zero target mutation.
- Recursive directory creation, delete, rename, binary writes, permission changes, and multi-file patches are out of scope.

### 4.4 `run_project_check`

Arguments: one closed `checkId` only:

- `git_status`
- `cargo_test_workspace`
- `python_unittest`

Rules:

- Always requires one-shot approval.
- The provider cannot supply executable, argv, shell text, cwd, environment, timeout, or output limits.
- Backend-owned profiles map each ID to a direct executable and fixed argument vector.
- Never invoke `cmd /c`, PowerShell, `sh -c`, `.bat`, `.cmd`, package installation, Git mutation, service control, database tools, Unity mutation, publish, deploy, or release commands.
- Cwd is the revalidated project root. Environment is cleared and rebuilt from a minimal non-secret allowlist.
- Default timeout is 120 seconds, combined local output cap is 1 MiB, provider-visible redacted output cap is 64 KiB, and only one check per task may run.
- Timeout or cancellation terminates and reaps the complete process tree. Windows uses a Job Object; other platforms retain an explicit documented process guarantee.

## 5. Tool lifecycle

```text
provider tool delta
  -> bounded accumulator
  -> strict JSON/schema validation
  -> backend plan + policy
  -> auto allow OR pending approval
  -> approval decision recorded
  -> pre-execution event durably committed
  -> root/path/hash revalidation
  -> execution
  -> audit receipt + normalized result
  -> provider tool-result message
  -> next provider completion round
```

Limits:

- maximum four calls in one provider response;
- maximum eight provider tool rounds per task;
- calls execute sequentially in provider order;
- only one pending approval per task;
- duplicate call IDs, duplicate indexes, missing IDs, unknown tools, malformed fragments, oversized JSON, and trailing unknown fields fail closed;
- denial returns a structured denied tool result and may continue the provider conversation;
- budget exhaustion produces a safe terminal failure, never an unbounded loop.

## 6. Approval contract

Each pending approval contains:

- random `approvalId` and provider `callId`;
- `taskId`, `sessionId`, `projectId`, runtime, tool name, risk;
- normalized arguments and target paths;
- current target hashes or missing-state assertion;
- bounded localized-safe summary and optional diff preview;
- `planDigest`, monotonically increasing revision, and five-minute expiry.

The UI offers `Approve once` and `Deny`. No persistent grant or full-access button is added.

The backend retrieves its stored plan; it never trusts arguments returned by the UI. Expired, replayed, cross-task, cross-session, cross-project, cancelled, terminal, wrong-digest, wrong-revision, and already-consumed decisions are rejected. Project or target drift invalidates approval.

Pending approvals are memory-only. Restart marks active work interrupted and never replays an uncertain action.

## 7. Events and durable ordering

Existing task event schema version 1 remains readable. Additive optional fields preserve old event logs.

- `toolStarted` and `toolFinished` gain optional `callId`; finished events may include bounded status and summary.
- `approvalRequested` gains `approvalId`, `callId`, `toolName`, `planDigest`, `expiresAt`, `targetPaths`, and optional preview.
- add `approvalResolved` with approval ID and `approved` or `denied`.
- `commandResult` gains optional duration, summary, truncation, and source metadata so broker-observed results are distinguishable from runtime-reported results.

For approved read/write/check calls, the runtime emits `approvalResolved` or a pre-execution `toolStarted` event through the synchronous backend sink, then checks cancellation again before any side effect. If persistence quarantines the task, cancellation wins and execution does not start.

Terminal events remove runtime handles and invalidate all pending approvals. Late results cannot reopen a terminal task.

## 8. Audit and recovery

Root backend persists an append-only bounded tool receipt journal under the session directory. Receipts contain IDs, plan digest, tool, normalized path/check ID, decision, actor, timestamps, pre/post hashes, exit code, duration, timeout/cancel/truncation flags, result code, and logical recovery reference.

Receipts never contain credentials, raw provider payloads, raw file contents, Authorization headers, full environment values, or unbounded command output.

Replacement writes store the bounded previous UTF-8 content and a manifest under app-owned session recovery storage. Recovery artifacts are not exposed to the provider. A create-only receipt records that restoration means removing the created file; this slice does not expose an automated delete operation.

## 9. Provider protocol

The OpenAI-compatible request advertises only the four static function schemas with `tool_choice: auto`.

The adapter accumulates streamed `tool_calls` by index and supports fragmented ID, name, and arguments fields. It appends the assistant tool-call message and backend-produced `role: tool` results before the next request. Text deltas remain normalized task events.

The provider sees only the result data required for the requested operation:

- list: safe relative entries;
- read: approved bounded text;
- write: success/denial/conflict code plus relative path and hashes, never recovery content;
- check: exit code, duration, truncation flag, and bounded redacted output.

The adapter never executes provider-defined schemas or tool names.

## 10. Frontend UX

The AI Dock replaces the disabled approval placeholder with a focused approval card showing:

- localized tool name and risk;
- action summary, normalized target paths, expiry, and bounded diff when available;
- `Approve once` and `Deny` buttons;
- submitting, approved, denied, expired, stale, failed, cancelled, and unavailable states.

Only one decision may be submitted. Runtime/project/session switches and unmount invalidate stale callbacks. Tool activity becomes a list keyed by call ID so concurrent history is not overwritten.

The UI never renders raw backend errors, arbitrary HTML, absolute app-data paths, credentials, or unredacted command output. English remains default/canonical and every new visible key has Vietnamese parity.

Settings explains that provider tool capability is governed and that approved project content may be sent to the configured provider. Preview mode remains side-effect-free and reports approval/execution unavailable.

## 11. Backend and Tauri layout

Canonical implementation lives under repository-root `backend/`, including broker, process runner, policy, receipts, and provider loop.

`app/src-tauri` adds only one typed control-plane command:

```text
respond_tool_approval(request)
```

It must not contain provider parsing, tool schemas, path checks, process construction, policy, persistence, or execution.

## 12. Out of scope

- Hermes tool execution
- arbitrary shell, executable, argv, environment, or cwd
- delete, rename, move, chmod, binary IO, recursive writes, or multi-file patch tools
- network fetch, browser, MCP mutation, Unity mutation, database/service control
- package installation, Git mutation, commit, push, publish, deploy, release
- scheduled or unattended tool execution
- persistent auto-approval, full-access mode, secret storage, or provider-defined tools

## 13. Acceptance evidence

Backend acceptance must cover strict schemas, fragmented tool calls, multiple rounds, budgets, denial, expiry, replay, drift, cancellation, persistence failure before side effects, secret filtering, reparse escape, atomic write/restore manifest, fixed command profiles, cleared environment, timeout/output bounds, process-tree termination, and no credential leakage.

Frontend acceptance must cover enabled approve/deny controls, single-submit lock, stale response rejection, multiple tool cards, safe localized errors, English default, Vietnamese parity, and side-effect-free preview mode.

Integration acceptance uses fake provider and local fixtures only. Real provider, native visual/accessibility, hosted CI, privileged Windows reparse fixtures, and provider credential flows remain `BLOCKED` unless actually authorized and observed.

Run focused tests, full frontend tests/typecheck/build/i18n, Rust format/tests/clippy, Python suite, distribution-boundary tests, and all repository local gates. A PASS claim records command, exit code, and artifact where applicable.

## 14. Restore and ownership

- Preserve unrelated dirty work and all existing untracked app/backend files.
- One writer owns each file at a time; investigation and review lanes are read-only.
- No generated adapter or canonical skill tree is edited.
- No `app/backend/` directory is created.
- New development remains uncommitted until the user separately authorizes commit.
