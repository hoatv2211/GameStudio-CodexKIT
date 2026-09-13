# Backend Health and Safe Diagnostics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Do not commit because repository `commit_policy` is `ask`; use task-scoped before/after review packages instead.

**Goal:** Replace synthetic Backend-page values with a safe, typed, backend-authoritative health snapshot in native and an explicitly unavailable projection in web preview.

**Architecture:** Root `backend/` owns snapshot derivation and safe code mapping. `app/src-tauri` forwards one no-argument query, `app/src/bridge.ts` owns native/preview transport, and `BackendPanel` renders only the typed snapshot.

**Tech Stack:** Rust + serde, Tauri 2, React 18, TypeScript, Fluent UI, Vitest, existing English-first i18n.

**Spec:** `docs/superpowers/specs/2026-09-09-backend-health-diagnostics-design.md`

## Global Constraints

- Reusable backend implementation belongs under repository-root `backend/`; never create `app/backend/`.
- Sidebar order remains `Sessions -> Expert Roles -> Scheduled Tasks -> Settings -> Backend`.
- English (`en-US`) is canonical/default; every new visible key has an exact Vietnamese counterpart.
- Diagnostics are read-only and manually refreshed; no polling, process/provider probe, service control, auto-repair, or external call.
- The response and UI never expose paths, filenames, IDs, provider metadata, environment values, prompts, command output, credentials, or raw error messages.
- `providerConfigured` means metadata exists only; runtime `unverified` does not mean executable/reachable.
- Preserve unrelated dirty work. Do not reset, clean, stage, commit, push, publish, install, invoke a provider, start a service, or mutate Unity.

---

### Task 1: Backend health snapshot and safe derivation

**Files:**
- Modify: `backend/src/backend.rs`
- Create: `backend/tests/backend_health.rs`

**Interfaces:**
- Produces: public serializable `BackendHealthSnapshot`, `StorageHealth`, `QueueHealth`, `PolicyHealth`, and their enums.
- Produces: `GameStudioBackend::get_backend_health(&self) -> Result<BackendHealthSnapshot, AppError>`.
- Preserves: `GameStudioBackend::list_runtimes()` through one shared private runtime-inventory helper.

- [ ] **Step 1: Write failing public-contract tests**

Add tests named:

```rust
healthy_snapshot_is_backend_authoritative_and_redacted
corrupt_workspace_maps_to_safe_limited_health
provider_configuration_is_projected_as_boolean_only
```

The healthy test opens a temp backend and asserts native source, RFC3339 `observedAt`, `ready/storageReady`, schema version `2`, held owner lock, idle queue with zero counts, ready governed policy, false provider configuration, and the three runtime descriptors. Serialize the result and assert it excludes the temp path plus sentinels `secret-value`, `workspace.json`, `baseUrl`, `model`, `sessionId`, and `taskId`.

The corrupt test opens the backend, replaces `workspace.json` with invalid bytes containing a private-path sentinel, calls health, and asserts `limited/storageCorrupt`, unavailable policy, `providerConfigured: null`, and no sentinel in serialized output.

The provider test saves one provider preset containing hostile name, endpoint, and model sentinels, then asserts only `providerConfigured: true` is projected and none of those values serialize. It then corrupts the persisted workspace and asserts `providerConfigured: null`, never false, with the sentinels still absent.

- [ ] **Step 2: Run the focused tests and verify RED**

Run:

```text
cargo test -p game-studio-backend --test backend_health
```

Expected: compile failure because the DTOs and `get_backend_health` do not exist.

- [ ] **Step 3: Add DTOs and safe storage mapping**

Implement the exact schema from the spec using serde camel-case enums and structs. Add a private `runtime_inventory() -> Vec<RuntimeInfo>` helper used by both public queries. Add a private mapping from allowlisted `AppError.code` values:

```text
state_missing -> storageMissing
state_unreadable | state_permission -> storageUnreadable
state_corrupt | state_invalid -> storageCorrupt
state_version -> storageVersion
all other codes -> storageLimited
```

Do not serialize or retain the error message.

- [ ] **Step 4: Derive queue and policy from one Core snapshot**

Under the `Core` mutex, count `Queued`, `Running`, `WaitingInput`, `WaitingApproval`, and `Interrupted` independently and clone/create the storage handle needed for diagnostics. Release `Core` before reading or validating workspace bytes. Active count is the checked sum of the first four and queue state is `idle` only at zero. Validate the bounded workspace document and settings before reporting ready storage/policy. Set native owner lock to held because `_owner` is retained by the live facade.

- [ ] **Step 5: Add a private-state counting regression test**

Inside `backend.rs` test module, seed sessions in each status and assert all five counters, active sum, and active queue state. The test must fail if any active status is omitted or `Interrupted` is counted active.

- [ ] **Step 6: Run focused and nearby Rust tests GREEN**

Run:

```text
cargo test -p game-studio-backend --test backend_health
cargo test -p game-studio-backend queue_health_counts_active_statuses_without_interrupted
cargo test -p game-studio-backend --test backend
```

Expected: all pass with zero warnings from the changed code.

### Task 2: Thin Tauri command and native/preview bridge

**Files:**
- Modify: `app/src/types.ts`
- Modify: `app/src/bridge.ts`
- Modify: `app/src/bridge.test.ts`
- Modify: `app/src-tauri/src/lib.rs`
- Modify: `app/src-tauri/tests/shell.rs`

**Interfaces:**
- Consumes: Rust `BackendHealthSnapshot` camel-case JSON from Task 1.
- Produces: TypeScript discriminated health types and `StudioBridge.getBackendHealth()`.
- Produces: Tauri command `get_backend_health` with no request payload.

- [ ] **Step 1: Write failing bridge tests**

Add one native test asserting:

```ts
await bridge.getBackendHealth();
expect(ipc.invoke).toHaveBeenLastCalledWith('get_backend_health');
```

Add one preview test asserting source `preview`; unavailable storage, queue, policy, owner lock, and runtimes; null queue counts; provider configuration follows only preview preset metadata; and no IPC/listener call occurs.

- [ ] **Step 2: Run the focused bridge test and verify RED**

Run:

```text
cd app && npm.cmd test -- --run src/bridge.test.ts
```

Expected: failure because `getBackendHealth` and the shared types are missing.

- [ ] **Step 3: Add exact TypeScript contracts**

Model the schema with literal unions. Queue count fields are `number | null`; native returns numbers and preview returns null. Policy mode is `'governed_developer' | null`; `providerConfigured` is `boolean | null` so unreadable native state is not mislabeled as unconfigured. Add `getBackendHealth(): Promise<BackendHealthSnapshot>` to `StudioBridge` only, not the smaller `WorkspaceBridge`.

- [ ] **Step 4: Wire native and truthful preview implementations**

Native invokes `get_backend_health` without arguments. Preview returns a fresh `observedAt`, `source: 'preview'`, unavailable native diagnostics, all-null queue counts, unavailable runtimes, and `providerConfigured: memoryWorkspace.providers.length > 0`. It must not use `activeTaskCount: 0` as fake native evidence.

- [ ] **Step 5: Register the thin Tauri query**

Use the existing `query_command!` macro and add the command to `generate_handler!`. Update the shell command allowlist test to include exactly `get_backend_health`. Do not add filesystem, process, provider, or generic diagnostic IPC.

- [ ] **Step 6: Run focused bridge and Rust-host checks GREEN**

Run:

```text
cd app && npm.cmd test -- --run src/bridge.test.ts
cargo test -p game-studio-desktop
```

Expected: all pass.

### Task 3: Backend page rendering, localization, and provenance

**Files:**
- Modify: `app/src/panels/BackendPanel.tsx`
- Modify: `app/src/panels/BackendPanel.test.tsx`
- Modify: `app/src/App.tsx`
- Modify: `app/src/i18n/en-US.ts`
- Modify: `app/src/i18n/vi-VN.ts`
- Modify: `app/src/styles.css`
- Modify: `app/UPSTREAM_PROVENANCE.json`

**Interfaces:**
- Consumes: `BackendHealthSnapshot` and `bridge.getBackendHealth()` from Task 2.
- Produces: `BackendPanel({ loadHealth? })`; no renderer-derived backend-truth props remain.

- [ ] **Step 1: Replace panel tests with failing snapshot behaviors**

Tests cover:

```text
loads one snapshot on mount and refreshes only on user action
suppresses a stale earlier refresh result
renders native ready and active queue evidence without raw codes
renders safe limited-storage copy without rejected error text
renders an explicit web-preview notice and unavailable counts
renders Vietnamese copy with no fallback marker
```

Use hostile sentinels in rejected errors and unknown enum values and ensure they never appear. Use a fixed `observedAt` with `vi.setSystemTime` so freshness copy is deterministic without expanding the public `BackendPanel({ loadHealth? })` interface.

- [ ] **Step 2: Run the focused panel test and verify RED**

Run:

```text
cd app && npm.cmd test -- --run src/panels/BackendPanel.test.tsx
```

Expected: failure because the panel still accepts renderer projections and cannot render the snapshot.

- [ ] **Step 3: Refactor the panel to snapshot-only rendering**

Keep the generation guard, cleanup invalidation, and manual refresh; do not add a StrictMode-breaking initial-load dedupe ref. Wrap invocation so synchronous loader throws become the same safe error state. Map storage codes through a closed safe lookup with an unavailable fallback. Render source notice, runtime rows, storage status/reason, queue state/counts, owner lock, policy, provider metadata state, and observation freshness. Never render `runtime.code`, arbitrary caught errors, or unknown values.

- [ ] **Step 4: Remove renderer-derived Backend props in App**

Render `<BackendPanel />`. Do not pass `settings`, provider count, or renderer active task count as backend evidence. Do not alter sidebar order or other views.

- [ ] **Step 5: Add English-first copy and exact Vietnamese parity**

Add safe keys for preview notice, observed time, ready/limited/unavailable storage reasons, active/unavailable queue, held/unavailable owner lock, ready/unavailable policy, configured-but-unverified provider metadata, and queue breakdown labels. English is the key authority; Vietnamese contains the exact same keys.

- [ ] **Step 6: Refine existing product-dashboard styles**

Use the established Fluent/dense-tool visual language. Improve hierarchy with a compact observation strip, status badges, and responsive diagnostic grid. Set `aria-busy` while loading; use status/alert live semantics; use a semantic runtime list and diagnostic definition list; give each badge a runtime-specific accessible name; render observation time as localized `<time>` with a safe invalid-date fallback; and make rows wrap without horizontal overflow at narrow widths or zoom. Do not introduce a second design system, marketing-page layout, decorative SVG, or unrelated shell redesign.

- [ ] **Step 7: Record the upstream concept reference**

Add `app/src/panels/BackendPanel.tsx` to `UPSTREAM_PROVENANCE.json` as `reference`, pointing to the pinned `RemoteWorkspaceStatusBadge.tsx` and noting that only explicit checking/ready/unavailable vocabulary was adapted; no code or assets were copied.

- [ ] **Step 8: Run focused frontend checks GREEN**

Run:

```text
cd app && npm.cmd test -- --run src/panels/BackendPanel.test.tsx src/App.test.tsx src/bridge.test.ts
cd app && npm.cmd run typecheck
cd app && node check-i18n.cjs
```

Expected: all pass and locale key sets are identical.

### Task 4: Integration review and verification evidence

**Files:**
- Create: `evidence/local/slice-3-backend-health-verification.jsonl`
- Verify only: all changed production/test files and `app/backend` absence.

**Interfaces:**
- Consumes: Tasks 1-3 complete and task-scoped reviews clean.
- Produces: fresh command/exit-code evidence and a whole-slice review report.

- [ ] **Step 1: Run full frontend verification**

```text
cd app && npm.cmd test -- --run
cd app && npm.cmd run typecheck
cd app && npm.cmd run build
cd app && node check-i18n.cjs
```

- [ ] **Step 2: Run full Rust verification**

```text
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

- [ ] **Step 3: Run every repository local gate**

```text
python -B scripts/sync_skill_resources.py . --check
python -B -m unittest discover -s tests -p "test_*.py"
python -B scripts/validate.py .
python -B scripts/route_eval.py .
python -B scripts/secret_scan.py .
python -B scripts/policy_check.py .
python -B scripts/external_collision_eval.py .
python -B scripts/doctor.py --check --root .
git diff --check
```

- [ ] **Step 4: Verify distribution and security boundaries**

Assert `app/backend` is absent, only root `backend/` owns reusable code, Tauri exposes only the no-argument typed query, locale keys match, provenance remains reference-only, and diagnostics contain no forbidden fields.

- [ ] **Step 5: Record evidence and obtain independent whole-slice review**

Append one bounded JSONL record per command with timestamp, command, exit code, and artifact where applicable. Record runtime UI, native Tauri, screen-reader, provider, scheduler, installer, and hosted-CI evidence as `BLOCKED` unless actually observed. Do not convert source/build success into runtime PASS.
