# Desktop Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans. Steps use checkbox syntax. User authorized implementation in root `app/`; do not ask for approval again for this slice.

**Goal:** Deliver an installable Windows foundation with provider onboarding, local project registration, idea briefs and read-only Unity MCP discovery.

**Architecture:** Tauri backend is the only network/filesystem execution boundary. React renders real local state and calls typed IPC; provider and engine diagnostics do not grant project mutation authority. This is slice 1 of the product spec, not the entire game-generating MVP.

**Tech Stack:** Tauri 2, Rust, React, TypeScript, Vite, Vitest/Testing Library. Pin lockfiles after resolving compatible versions; do not change host toolchains.

**Spec:** [Product design](../specs/2026-09-08-internal-game-studio-desktop-design.md).

## Global Constraints

- User-selected location: `app/` in this checkout on `dev/app`; no new repository, worktree, branch, commit or push.
- Preserve existing untracked spec. Only main agent edits docs outside app, root ignore rules and packaging boundary tests.
- No changes to canonical skills, registries, generated resources, private projects or `.research/`.
- No Unity mutation, service control, reading `.env`, discovery/use of existing credentials or paid API requests in this development run.
- New dependencies/build artifacts inside app are authorized normal implementation; do not install system dependencies without permission.
- Test transport against local ephemeral fake servers only. Do not connect to existing provider/Unity services automatically.
- Renderer has no general filesystem, shell or HTTP access. Secrets are never persisted in ordinary JSON or localStorage.
- Read-only connection checks do not imply gameplay or full tool execution works.
- Product label for this foundation: `Game Studio`, a neutral working title; MOStudio Kit identity unchanged.
- Persist only bounded structured settings/briefs/project references in application-local data. Corrupt state must surface an error, never silently reset user data.
- Session-only credentials are acceptable for the foundation and must be labeled; persistent OS vault integration is a later acceptance gate if not delivered here.
- Foundation protocol: OpenAI-compatible provider diagnostic, Streamable HTTP MCP JSON/SSE discovery. Unsupported stdio/legacy SSE clearly reported rather than guessed.
- Dependency helpers use existing package managers; no custom generator is needed for this one app. Three-plus configuration files are one bounded scaffold, not separate manual production jobs.

## Scope and UI contract

Basic first-run workspace: sidebar with Projects, Ideas, Connections; main panel with project/idea list and clear empty states; connection status rail with explicit unconfigured/unverified/connected/failed states. Dark neutral workspace with restrained teal accent, system typography, accessible keyboard/focus styles, no fake statistics or pre-seeded success. Forms and lists must work at 1000px window width and narrower browser preview.

Required working flows:

1. Save a provider preset (name/base URL/model) without saving secret. Test model listing with user-entered session credential. Optional explicitly confirmed small generation/tool-call probe verifies capabilities separately, never executes returned tools. Network requests have timeout, body bounds and no redirect credential forwarding.
2. Register an existing Unity project via explicit selected/pasted path. Read only `ProjectSettings/ProjectVersion.txt` and required markers, reject missing/non-Unity/network/reparse targets, record canonical root/version, de-duplicate. Never enumerate project source or send it to the provider in diagnostics.
3. Create a New Idea brief and keep it locally. Clearly label project generation unavailable in foundation; creating a brief must not pretend a Unity project exists.
4. Configure MCP endpoint; initialize handshake, initialized notification, tools/resources listing via JSON or SSE. Read project-info only if explicitly discovered and recognized. Compare returned project path with selected registered project; status is unverified discovery if path identity cannot be confirmed. Never call arbitrary tools, start server or install Unity bridge. Release/expire probe sessions appropriately.
5. Refresh preserves non-secret settings/projects/briefs; preview outside Tauri explicitly cannot perform native probes. Validation errors are visible; no uncaught rejected promises, raw backend/provider error bodies or secret echoes.

### Task 1: Build the executable foundation

**Owner:** one generic implementation worker, allowed write scope `app/**` only, plus its assigned ignored report. No child agents.

**Files:**
- `app/package.json`, `app/package-lock.json`, `app/index.html`, `app/tsconfig.json`, `app/vite.config.ts`, `app/.gitignore`.
- `app/src/main.tsx`, `app/src/App.tsx`, `app/src/styles.css`, `app/src/bridge.ts`, `app/src/types.ts`.
- `app/src/features/connections.tsx`, `app/src/features/projects.tsx`, `app/src/features/ideas.tsx`.
- `app/src/App.test.tsx`, `app/src/test/setup.ts` and focused tests alongside validation/state modules as needed.
- `app/src-tauri/Cargo.toml`, `app/src-tauri/Cargo.lock`, `app/src-tauri/build.rs`, `app/src-tauri/tauri.conf.json`, `app/src-tauri/capabilities/default.json`.
- `app/src-tauri/src/main.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/state.rs`, `app/src-tauri/src/provider.rs`, `app/src-tauri/src/mcp.rs`, `app/src-tauri/src/project.rs`, `app/src-tauri/src/network.rs`.
- `app/src-tauri/tests/foundation.rs`, `app/README.md`. Split test support if needed, no unrelated files.

**Interfaces:**
- UI consumes `load_workspace()`, `save_provider(preset)`, `add_idea(brief)`, `register_project(path)`, `probe_provider(request)`, `probe_mcp(request)` as typed IPC. Backend owns truth and validation; never trust renderer-only validation.
- Workspace contains providers (non-secret), projects (canonical path/version), ideas (ID/title/description/createdAt), schema version. Probe requests carry transient credential, endpoint/model or selected project ID; probe results return safe status/detail and independently observed capabilities. No generic `execute`, filesystem or shell command.
- Rust serde serialization and frontend types must agree, preferably camelCase wire fields. Define actual types in `types.ts` and backend state structs; use discriminated status, not success booleans that conflate discovery and identity.
- Network URL policy accepts HTTPS and explicit loopback HTTP only, rejects userinfo/query/fragment and non-loopback HTTP. Apply it on backend for provider and MCP, disable redirects and ambient proxy routing to loopback. Do not log full URLs/errors that can contain sensitive input.

- [x] **Write tests and observe RED before implementing each boundary.** Example independent URL expectations:

```rust
#[test]
fn blocks_plain_http_off_machine() {
    assert!(validate_endpoint("http://192.0.2.1/v1").is_err());
}
#[test]
fn accepts_explicit_loopback_gateway() {
    assert!(validate_endpoint("http://127.0.0.1:20128/v1").is_ok());
}
```

Add real behavior cases for invalid credentials/URL shape, oversized response, 401, redirect, malformed JSON/SSE, tool-call capability absent, MCP protocol/id mismatch, foreign project identity, missing Unity markers, duplicate canonical path, corrupted local state, and concurrent state update preservation. Test fixture servers bind loopback ephemeral ports; no real services touched.

UI test example (adapt imports to actual module interfaces, keep the observable assertions):

```tsx
it('does not turn an idea brief into a generated project', async () => {
  render(<App />);
  await userEvent.click(screen.getByRole('button', { name: /ý tưởng/i }));
  expect(screen.getByText(/chưa tạo project Unity/i)).toBeVisible();
});
```

Test non-secret persistence and request shaping at the actual backend/bridge boundary, not only a mock rendering. Mock IPC only for UI-specific tests; backend has real tempfile and fake-HTTP integration coverage.

- [x] **Create minimal scaffold/config and implement tested modules.** Standard entry wiring:

```tsx
import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './styles.css';
createRoot(document.getElementById('root')!).render(<React.StrictMode><App /></React.StrictMode>);
```

Use atomic/non-destructive local state replacement and a single backend writer. Corruption, permission errors and connection failures produce safe typed errors. Probe state resets when inputs/selected project change, so stale green status cannot authorize another endpoint/project. Disable duplicate in-flight buttons; cancellation and timeout settle UI back to a usable state. Do not use innerHTML for tool output.

- [x] **Verify GREEN and package.** Run from `app/`: `npm.cmd test -- --run`, `npm.cmd run typecheck`, `npm.cmd run build`; run Rust tests using the checked-in Cargo manifest. Use `npm.cmd run desktop` for dev and `npm.cmd run package` for installer. Include those scripts, use locked dependencies and document required host prerequisites. Compile/build errors must be resolved or explicitly reported with exact commands/exit codes. Do not install the produced package on this machine.
- [x] **Self-review and report.** Write RED/GREEN evidence, changed-file list, artifacts and limitations into assigned report. No commits. Test/build only your scope, not full KIT suite. Report actual packaged path and whether native GUI was observed; do not conflate web preview with native runtime.

### Task 2: Preserve KIT boundaries and integrate evidence

**Owner:** main agent. Files: root `.gitignore`, the product spec, this plan, `tests/governance/test_app_distribution_boundary.py`, ignored verification/review artifacts. Canonical helpers are read-only unless a demonstrated app-introduced defect requires a bounded fix.

**Interfaces:** Consume Task 1's app source/commands and generated installer. Preserve `.codex-plugin/plugin.json` exposing `./skills/` and registry-derived adapters. `app/` must not appear as a generated skill/agent or be copied into generated Hermes/Codex payloads.

- [x] **Update spec location and ignore only dependency/build/runtime outputs.** Keep `app/**` source visible. Do not ignore the whole app or suppress scanner findings in source.
- [x] **Add a targeted packaging characterization test for this new boundary.** Use existing `generate_adapter` and `temporary_directory` fixtures with a fake app marker. Assert generated Hermes and Codex trees do not include the marker or an `app` directory; verify canonical skills are still present. This protects a new integration assumption; no product code changes needed if existing behavior already satisfies it.

```python
with temporary_directory() as tmp:
    destination = Path(tmp) / "codex"
    generate_adapter(ROOT, "codex", destination)
    self.assertFalse((destination / "app").exists())
    self.assertTrue(any(destination.rglob("SKILL.md")))
```

- [x] **Review uncommitted diff and run app integration/visual checks.** Package review includes new files, not only tracked diffs. Confirm renderer IPC matches real backend. Browser preview uses an app-owned loopback dev server and clearly names native-only limitations. Capture visual evidence if browser automation is available; no fake runtime PASS.
- [x] **Run required KIT local gates after app tests stop.** `sync_skill_resources --check`, full `unittest discover`, `validate`, `route_eval`, `secret_scan`, `policy_check`, `external_collision_eval`, `doctor --check`. Do not run repository scanner concurrently with tests creating/deleting `.tmp-test-*` directories.
- [x] **Record evidence and handoff.** Distinguish source/test/package/UI/protocol integration from live Unity/provider acceptance. Report foundation completion separately from pending mutation/New Idea generation/multi-task runtime. Preserve source and ignored recovery ledger; no merge/commit/push or cleanup deleting evidence.

## Plan preflight and follow-on scope

The sole shared interface is backend IPC consumed by React; one app worker owns both sides, so there is no concurrent writer disagreement. Main agent owns only outer repository boundaries. Task 2's assertions consume Task 1's artifact without changing it. Missing real credentials/Unity project are runtime evidence blockers, not reasons to fake connections or stop building local fixtures.

Full product acceptance A3-A10 requires later slices for approved mutation,
New Idea generation, scheduler/locks and recovery. They are intentionally not
claimed by this foundation plan. No autonomous gameplay agent is advertised
as implemented until those slices earn evidence.

## Completion addendum — 2026-09-08

The approved foundation slice is complete on the live untracked `dev/app` snapshot.
The final review sequence closed the bounded MCP shutdown race, malformed provider
capability parsing, current and legacy Coplay `project_info` identity discovery, and
pretty-printed JSON compatibility. Independent scoped review returned `ALL ADDRESSED`
with no open Critical, Important, or Minor finding. Final authority is
`.superpowers/sdd/2026-09-08-desktop-foundation/foundation-final-contract-review-package.md`.

Fresh final evidence: frontend 12/12, provider 13/13, MCP 24/24, Rust 70/70,
typecheck, Vite build, format, Clippy, package, boundary test, and native EXE smoke all
exit 0. The final EXE SHA-256 is
`b21a99168fe0f61c9bfe8ecc7be1432b3f18344b7e3627f9b7e313597173ca58`.
The one red full-repository unittest remains the independently scoped stale dogfood
fixture; all other required KIT gates pass. This closure does not authorize or claim
clean-machine installation, credentialed provider calls, real Unity MCP binding,
Unity mutation, project generation, scheduler/recovery, signing, publication, or the
remaining full-product acceptance criteria.
