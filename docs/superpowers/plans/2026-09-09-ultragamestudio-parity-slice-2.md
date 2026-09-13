# UltraGameStudio parity slice 2 implementation plan

> **For agentic workers:** Use the repository operating contract and keep one writer per exact path. This plan is approved by the user's instruction to proceed with the recommended parity work; do not commit or push without a separate authorization.

**Goal:** Replace the remaining Expert Roles and Scheduled Tasks placeholders and expand the local-first settings surface toward the pinned UltraGameStudio experience while preserving the root `backend/` boundary, English-first copy, and Vietnamese parity.

**Architecture:** Keep the Tauri host thin and put reusable role, schedule, validation, and persistence logic in `backend/`. The React layer consumes typed projections and owns presentation only. First ship safe, fully testable local projections and action seams; then connect scheduler execution through the existing governed task pipeline, never through a generic shell or network escape hatch.

**Tech Stack:** Rust workspace (`backend/`, `app/src-tauri`), React 18 + TypeScript + Fluent UI, Vitest, serde JSON persistence, existing i18n bridge.

**Reference:** `docs/superpowers/specs/2026-09-09-ultragamestudio-parity-vertical-slice-design.md`; pinned upstream reference recorded in `app/UPSTREAM_PROVENANCE.json`.

## Global constraints

- Reusable backend implementation belongs under repository-root `backend/`; never create `app/backend/`.
- Sidebar order remains `Sessions → Expert Roles → Scheduled Tasks → Settings → Backend`.
- English (`en-US`) is canonical/default; every new visible key must have an exact Vietnamese counterpart.
- All renderer/backend boundaries remain typed, bounded, and deny unknown fields; no generic execute/read/write/fetch IPC.
- Scheduled execution is opt-in and governed; UI actions may create/update/cancel local schedule records but must not silently run a provider or mutate a project.
- Provider credentials remain transient and are never persisted in role or schedule records.
- Preserve all unrelated dirty work; no reset, clean, commit, push, installer execution, provider call, or Unity operation.

---

### Packet 1: Expert Roles projection and panel

**Owner:** frontend role worker, then root integrator for shared wiring.

**Files:**
- Create: `app/src/panels/ExpertRolesPanel.tsx`
- Test: `app/src/panels/ExpertRolesPanel.test.tsx`
- Modify later by integrator: `app/src/App.tsx`, `app/src/types.ts`, both locale catalogs, `app/src/styles.css`

**Contract:** A role has stable `id`, localized display name/description, domain tags, supported engines, and availability. The panel supports search, domain/engine filtering, selection, detail, and an `onComposeRole(roleId)` seam that inserts a structured role ID into the composer; it never sends role bodies or credentials.

**Completion:** Empty/loading/error/ready states are localized and accessible; selection is keyboard reachable; tests cover filtering, selection, action callback, and no raw prompt injection.

### Packet 2: Scheduled Tasks projection and panel

**Owner:** frontend schedule worker, then root integrator for shared wiring.

**Files:**
- Create: `app/src/panels/ScheduledTasksPanel.tsx`
- Test: `app/src/panels/ScheduledTasksPanel.test.tsx`
- Modify later by integrator: `app/src/App.tsx`, `app/src/types.ts`, both locale catalogs, `app/src/styles.css`

**Contract:** A schedule has stable ID, title, prompt summary, cadence, next-run timestamp, enabled state, project/session scope, and status. The panel supports status filtering, create/edit/cancel/toggle callbacks, safe empty/loading/error states, and localized relative dates. It renders no secret, arbitrary path, or raw runtime output.

**Completion:** Tests cover filtering, disabled state, next-run formatting, callback payloads, cancellation confirmation seam, and Vietnamese rendering.

### Packet 3: Backend role and schedule contracts

**Owner:** root or a later backend worker after Packets 1–2 settle.

**Files:**
- Create/modify: `backend/src/model.rs`, `backend/src/storage.rs`, `backend/src/backend.rs`, `backend/src/lib.rs`
- Tests: `backend/tests/roles.rs`, `backend/tests/schedules.rs`
- Modify: `app/src-tauri/src/lib.rs`, `app/src/bridge.ts`, `app/src/types.ts`

**Contract:** Add narrow typed commands `list_expert_roles`, `list_scheduled_tasks`, `create_scheduled_task`, `update_scheduled_task`, and `cancel_scheduled_task` only after request/response schemas, bounds, migration defaults, and ownership locks are specified. Persist schedule metadata without credentials; use the existing task pipeline for any future execution.

**Completion:** Unknown fields, invalid IDs, unsafe cadence, path escapes, oversized prompt/title, duplicate IDs, and corrupted records fail closed; migration preserves old state and corrupt sources.

### Packet 4: Settings ecosystem foundation

**Owner:** root integrator after the shared types are stable.

**Files:**
- Create: `app/src/panels/SettingsSections.tsx`, `app/src/panels/ProviderChannelsPanel.tsx`
- Modify: `app/src/panels/SettingsPanel.tsx`, `app/src/App.tsx`, `app/src/types.ts`, `app/src/bridge.ts`, both locale catalogs, `app/src/styles.css`
- Tests: matching panel/integration tests

**Contract:** Add tabs/sections for General, Runtime/Models, Provider Channels, MCP diagnostics, and Shortcuts. Start with read-only projections and safe transient credential entry; persist only non-secret provider metadata and settings through typed backend DTOs.

**Completion:** Default English and Vietnamese parity, keyboard navigation, no credential echo/persistence, error rollback, and no fake “connected” status without a probe result.

### Packet 5: Integration and verification

**Owner:** root.

**Verification:**

```text
cd app && npm.cmd test -- --run
cd app && npm.cmd run typecheck
cd app && node check-i18n.cjs
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features -- -D warnings
python -B scripts/validate.py .
python -B scripts/route_eval.py .
python -B scripts/secret_scan.py .
python -B scripts/doctor.py --check --root .
git diff --check
```

Record fresh results in `evidence/local/slice-2-verification.jsonl`. Real provider, hosted CI, screen-reader, and populated Unity runtime claims remain `BLOCKED` unless separately authorized and observed.
