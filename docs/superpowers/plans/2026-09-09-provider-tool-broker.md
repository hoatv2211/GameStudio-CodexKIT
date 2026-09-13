# Provider Tool Broker Implementation Plan

**Spec:** `docs/superpowers/specs/2026-09-09-provider-tool-broker-design.md`  
**Goal:** Deliver the first governed OpenAI-compatible provider tool loop with four typed tools, one-shot approval UX, root-backend execution, audit/recovery evidence, English default, and Vietnamese parity.

## Global constraints

- Reusable backend code lives only under repository-root `backend/`; never create `app/backend/`.
- `app/src-tauri` remains a thin typed host with no provider, policy, path, process, or persistence logic.
- Use strict TDD: add a focused behavior test, observe the expected RED failure, implement the minimum GREEN behavior, then refactor while green.
- Preserve existing event-log compatibility and unrelated dirty/untracked work.
- Provider and renderer input are untrusted. No generic shell/filesystem/HTTP IPC is allowed.
- No credential access, real provider prompt, service control, database mutation, Unity mutation, commit, push, publish, destructive cleanup, or generated-adapter edits.
- English is canonical/default and all new visible strings have exact Vietnamese key parity.
- Reviews are read-only. One writer owns a file at a time. Root integrator owns shared interfaces and final evidence.

### Task 1: Broker contracts, policy planning, and approval state

**Owned files:**

- Create `backend/src/tool_broker/mod.rs`
- Create `backend/src/tool_broker/model.rs`
- Create `backend/src/tool_broker/policy.rs`
- Create `backend/tests/tool_broker_contract.rs`
- Modify `backend/src/lib.rs`

Implement strict four-tool argument models, static JSON schemas, normalized plans, risk decisions, SHA-256 digests, five-minute one-shot approval records, sequential call budgets, cancellation, expiry, replay/digest/task/session/project rejection, and per-project writer leases. Do not execute files or commands yet.

Focused verification:

```text
cargo test -p game-studio-backend --test tool_broker_contract
```

### Task 2: Confined file tools, audit receipts, and recovery manifests

**Owned files:**

- Create `backend/src/tool_broker/files.rs`
- Create `backend/src/tool_broker/receipt.rs`
- Create `backend/tests/tool_broker_files.rs`
- Modify `backend/src/policy.rs`
- Modify `backend/src/workspace.rs`
- Modify `backend/src/storage.rs`

Implement bounded listing, approved text read, expected-hash/create-only text write, sensitive-path denial, missing-target parent validation, reparse/symlink rejection, bounded diff preview, app-data recovery copy/manifest, same-directory atomic replacement, post-write hash verification, and append-only sanitized receipts.

Tests must prove no target mutation on persistence failure, denial, cancellation, expiry, hash drift, path escape, secret path, reparse target, or atomic replacement failure.

Focused verification:

```text
cargo test -p game-studio-backend --test tool_broker_files
```

### Task 3: Bounded direct process runner and check profiles

**Owned files:**

- Create `backend/src/process.rs`
- Create `backend/src/tool_broker/checks.rs`
- Create `backend/tests/tool_broker_checks.rs`
- Create bounded test fixtures under `backend/tests/fixtures/tool-checks/`
- Modify `backend/src/runtime/codex_cli.rs` only to reuse the shared process-tree primitive
- Modify `backend/Cargo.toml` only if a tested dependency is required

Implement closed check IDs, direct executable/argv mapping, root cwd, minimal cleared environment, timeout, cancellation, 1 MiB local output bound, 64 KiB redacted provider result, and complete child-tree termination. No shell or provider-supplied command material is accepted.

Focused verification:

```text
cargo test -p game-studio-backend --test tool_broker_checks
cargo test -p game-studio-backend --test codex_cli
```

### Task 4: Provider multi-round tool protocol

**Owned files:**

- Modify `backend/src/runtime/provider_chat.rs`
- Modify `backend/src/runtime/mod.rs`
- Modify `backend/tests/provider_chat.rs`
- Add provider fixtures only under `backend/tests/fixtures/`

Advertise the four static schemas, accumulate fragmented streamed tool calls, validate IDs/names/arguments, invoke the broker sequentially, append assistant tool-call and `role: tool` messages, continue provider rounds, enforce call/round/byte budgets, and return structured deny/failure results without tool recursion. Remove credential-bearing `Debug` exposure.

Focused verification:

```text
cargo test -p game-studio-backend --test provider_chat
```

### Task 5: Backend facade, durable event ordering, and thin IPC

**Owned files:**

- Modify `backend/src/model.rs`
- Modify `backend/src/task.rs`
- Modify `backend/src/backend.rs`
- Modify `backend/tests/backend.rs`
- Modify `backend/tests/task_contract.rs`
- Modify `app/src-tauri/src/lib.rs`
- Modify `app/src-tauri/tests/shell.rs`

Wire provider tasks to the active registered project and broker, enrich additive event fields, add `approvalResolved`, distinguish broker-observed command evidence, invalidate approvals on cancellation/terminal state, remove terminal handles, and expose only typed `respond_tool_approval` IPC. Approval-resolved/pre-execution events must be synchronously persisted before a write/check starts.

Focused verification:

```text
cargo test -p game-studio-backend --test backend --test task_contract
cargo test -p game-studio-desktop
```

### Task 6: Approval UX, tool history, bridge, and localization

**Owned files:**

- Modify `app/src/types.ts`
- Modify `app/src/bridge.ts`
- Modify `app/src/bridge.test.ts`
- Modify `app/src/studio/types.ts`
- Modify `app/src/studio/taskEvents.ts`
- Modify `app/src/studio/taskEvents.test.ts`
- Modify `app/src/panels/AIDock.tsx`
- Modify `app/src/panels/AIDock.test.tsx`
- Modify `app/src/panels/ToolActivityCard.tsx`
- Modify `app/src/App.tsx`
- Modify `app/src/App.test.tsx`
- Modify `app/src/i18n/en-US.ts`
- Modify `app/src/i18n/vi-VN.ts`
- Modify `app/src/styles.css`

Replace the disabled approval placeholder with `Approve once` and `Deny`, show bounded plan/target/diff information, lock duplicate submissions, reject stale completions, keep preview side-effect-free, render multiple call-ID-keyed tool activities, localize safe state/error codes, and add the provider-content disclosure in Settings.

Focused verification:

```text
cd app && npm.cmd test -- --run src/studio/taskEvents.test.ts src/panels/AIDock.test.tsx src/App.test.tsx src/bridge.test.ts
cd app && node check-i18n.cjs
```

### Task 7: Integration, provenance, independent review, and evidence

**Owned files:**

- Modify `app/UPSTREAM_PROVENANCE.json` only for materially referenced implementation files
- Create `.superpowers/sdd/2026-09-09-provider-tool-broker/` reports through the SDD workflow
- Create `evidence/local/provider-tool-broker-verification.jsonl`
- Modify `tests/governance/test_app_distribution_boundary.py` only if a real uncovered boundary requires it

Run a fake-provider end-to-end flow covering list, approved read, denied write, approved write with hash guard, approved check, cancellation, and multi-round completion. Verify `app/backend/` is absent and the root backend remains excluded from distributed plugin outputs.

Fresh full verification:

```text
cd app && npm.cmd test -- --maxWorkers=1
cd app && npm.cmd run typecheck
cd app && npm.cmd run build
cd app && node check-i18n.cjs
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features -- -D warnings
python -B -m unittest discover -s tests -p "test_*.py"
python -B scripts/sync_skill_resources.py . --check
python -B scripts/validate.py .
python -B scripts/route_eval.py .
python -B scripts/secret_scan.py .
python -B scripts/policy_check.py .
python -B scripts/external_collision_eval.py .
python -B scripts/doctor.py --check --root .
git diff --check
```

Record exact commands, exit codes, counts, artifact paths, snapshot hash, and honest `BLOCKED` limitations. Do not convert source/build success into native visual, accessibility, real-provider, hosted-CI, or privileged reparse PASS.

## Execution rulings

- Ruling: execute in the current dirty `dev/app` worktree because the authoritative app/backend baseline is uncommitted and would be omitted from a new worktree. Cost if wrong: broader diff review and collision risk; mitigate with strict file ownership, manifests, and independent reviews.
- Ruling: all provider reads of file contents require one-shot approval; file listing alone is auto-allowed. Cost if wrong: more approval friction, but no silent content egress.
- Ruling: command tools use only three fixed validation profiles in this slice. Cost if wrong: projects using other build systems wait for a later reviewed profile instead of receiving arbitrary command execution.

