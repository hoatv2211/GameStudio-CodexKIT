# Practical Studio Execution Implementation Plan — P0/P1

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` to implement task-by-task after approval. Steps use checkbox syntax. No automatic delegation, commit, push, service control or live-project mutation.

**Goal:** Hoàn thành một coding packet trong native app với diff, acceptance evidence và recovery, không cần người dùng tự nối các công cụ ngoài app.

**Architecture:** Giữ Rust backend/thin Tauri host/React. Thêm work-packet coordinator quanh task runtime và tool broker hiện có; backend là authority, UI là projection. Chưa làm DAG editor, multi-agent scheduler hay asset pipeline.

**Tech Stack:** Rust workspace, Tauri 2, React 18, Fluent UI, TypeScript, Vitest, Rust integration tests, Python unittest fixture; tái sử dụng dependencies đã pin.

**Spec:** `docs/superpowers/specs/2026-09-11-practical-studio-execution-design.md`.

**Status:** IMPLEMENTED WITH LOCAL ACCEPTANCE VERIFIED, execution approved by HoaTV. Tasks 0–6, the source-matched package, and the packaged fake-provider cancellation flow are verified. Live-provider evidence remains blocked; P2–P5 remain gated by separate evidence/approval.

## Completion audit — 2026-09-12

- **Task 0:** `Verified`. Baseline HEAD, dirty snapshot, reproducible RED fixture, exact baseline archive and restore mapping are recorded in `evidence/local/practical-studio-p1/baseline-restore-manifest.json`. A disposable extraction matched all 554 tracked baseline file hashes and kept all 212 current untracked paths absent.
- **Tasks 1–3:** `Verified`. Packet state, durable journal/recovery, strict runtime binding, scoped broker writes, trusted checks, drift invalidation, deny/cancel behavior and fresh-attempt repair are covered by Rust contract and production-broker E2E tests.
- **Tasks 4–5:** `Verified` at source/test level. Typed IPC, practical workflow-to-packet draft, provider fail-closed state, retry, EN/VI parity and bounded artifact preview are covered by frontend/Rust tests. Native interaction evidence is not implied.
- **Task 6 package:** `Verified`. Frontend 31 files / 248 tests, Rust workspace, Clippy, Python 1,021 tests with 9 skips, local gates, source-matched EXE/NSIS/MSI hashes and a bounded hidden-process launch all exited 0.
- **Task 6 native/live acceptance:** packaged local fake-provider success/deny/cancel evidence is `Verified`; live-provider acceptance remains `BLOCKED` because no live credential or approved governed live session was supplied. No installer, Unity project or private project was mutated.
- Evidence receipt: `evidence/local/practical-studio-p1/implementation-receipt.md`.

### Continuation audit — UI and preview usability

- **Preview first-load failure fixed:** the browser bridge now initializes a schema-two workspace and returns an honest empty session list. Create/start/runtime operations remain unavailable in preview and still fail closed.
- **Operational typography fixed:** session metadata, evidence, approval, tool activity, artifact and status copy now have a tested readability floor of 11px for captions and 12px for decision copy. No 8–10px operational rule remains in `app/src/styles.css`.
- **Responsive hierarchy fixed:** at <=1199px the context pane becomes the existing drawer and secondary status items are hidden; 1024x768 and 620x760 screenshot artifacts show no status-bar overlap.
- **Continuation verification:** frontend 32 files / 251 tests, typecheck, build, i18n, package, read-only smoke and exact-PID launch all passed fresh after these changes. Native UI interaction remains `BLOCKED` for the same external Computer Use credential blocker.
- **Design-taste decision:** retained Fluent UI and the existing dark teal command-center language because this is a dense native devtool, not a marketing page. The applied design dials remain `DESIGN_VARIANCE 5 / MOTION_INTENSITY 3 / VISUAL_DENSITY 5`; the work focused on hierarchy, readable states and recovery, not decorative motion.

### Cancellation semantics continuation — 2026-09-12

- **Implemented:** `TaskFailed { code: "task_cancelled" }` is now classified as cancellation in backend core projection, recovery validation/replay, work-packet terminal routing, and the frontend task reducer. Ordinary failure codes remain `Failed`.
- **Verified:** RED/GREEN focused tests cover backend state/recovery/packet mapping (`2/2`) and frontend projection (`8/8`); full Rust workspace and frontend suites remained green after the change.
- **Native evidence:** packaged success/deny fixture evidence is preserved. The cancellation race fix is covered by focused Rust tests and a fresh packaged rerun under `evidence/local/practical-studio-p1/native-cancel-rerun-20260912/`: one provider request, renderer/session/packet `Cancelled`, exactly one terminal event, and unchanged fixture.
- **Resolution:** `BLOCKED_NATIVE_CANCEL_RACE` is closed for the local fake-provider path. Live provider, restart, repair, and installer acceptance remain separately gated and are not claimed here.

## Global Constraints

- English canonical/default; Vietnamese parity; không thêm raw user-visible string ngoài i18n contract.
- Source scope: `backend/`, `app/`, test fixtures và docs liên quan; không thay canonical skills/registries/plugin version trong P1.
- `.research/repos/UltraGameStudio` pinned/read-only. Dùng pattern, không vendor toàn bộ implementation.
- No generic shell/filesystem/network IPC, credential access, service/database/Unity mutation, installer execution, destructive cleanup, commit, or push.
- Mọi write phải thuộc approved scope và pre-change manifest. Reviewer: HoaTV. Integrator sở hữu shared contracts; mặc định một implementation lane.
- Check profiles là trusted backend definitions; runtime không được sửa check/test rồi tự chứng minh pass.
- Maturity khác evidence. Mock/unit/build success không thay native/live-runtime acceptance.
- Dùng existing tooling cho repeated checks; không tạo runner/framework mới chỉ để gom lệnh.
- Trước mỗi task đọc lại spec, kiểm tra dirty drift; dừng khi scope overlap không thể bảo toàn.

## Contract và dependency order

Task 0 → 1 → 2 → 3 → 4 → 5 → 6. Task là đơn vị review, mỗi task có RED → minimal implementation → GREEN → diff review. Không tự commit sau task.

`WorkPacket` và `CheckEvidence` dùng fields/states ở spec §4. Wire JSON dùng camelCase, Rust dùng snake_case, unknown fields bị từ chối. Existing `TaskStatus` không đổi nghĩa; packet completion là lớp riêng.

Typed IPC đề xuất: `create_work_packet`, `get_work_packet`, `start_work_packet`, `retry_work_packet`. Request mang `projectId`, `packetId` khi đã có, `expectedRevision`; draft request thêm `title`, `prompt`, `allowedPaths`, `checkIds`, `runtime`. Response là backend-issued `WorkPacket`. Cancel và tool approval tiếp tục dùng task commands hiện có. Không có IPC `mark_verified`.

## Task 0 — Freeze baseline và fixture

**Owner:** Integrator. **Files:** đọc `app/README.md`, `app/package.json`, `backend/src/backend.rs`, `backend/src/tool_broker/model.rs`; tạo fixture `backend/tests/fixtures/practical_loop/reward.py`, `backend/tests/fixtures/practical_loop/test_reward.py` sau approval.

- [ ] Ghi branch/HEAD, dirty manifest, package/source hashes và runtime readiness vào `evidence/local/practical-studio-p1/`; không ghi credential/env dump.
- [ ] Backup đúng scope dự kiến trước sửa; ghi source hash và restore mapping. Test restore trên bản copy, không restore đè checkout.
- [ ] Chạy baseline frontend/Rust và local gates ở cuối plan; tách pre-existing failures.
- [ ] Tạo fixture buggy: `reward(level)` trả `max(0, level - 1) * 10`; regression giữ `assert reward(3) == 30`, `assert reward(0) == 0`. Chạy RED dự kiến bằng `python -B -m unittest discover -s backend/tests/fixtures/practical_loop -p "test_*.py"`.
- [ ] Không thêm fixture vào production test discovery tự động. Khi smoke, copy vào disposable approved root; chỉ `reward.py` được runtime sửa.
- [ ] Ghi baseline thao tác từ open project đến failing result. Thiếu native/runtime access ghi BLOCKED, không tạo số liệu giả.

**Exit:** Có snapshot/restore manifest và reproducible RED fixture; không có project thật bị sửa.

## Task 1 — Work packet state và evidence eligibility

**Create:** `backend/src/work_packet/mod.rs`, `backend/src/work_packet/model.rs`, `backend/src/work_packet/reducer.rs`, `backend/tests/work_packet_contract.rs`.
**Modify:** `backend/src/lib.rs` để export module.
**Interface:** `reduce_packet(packet: &WorkPacket, event: &PacketEvent) -> Result<WorkPacket, AppError>`; `PacketEvent` chứa backend-issued revision, sequence và payload typed. Các payload: `Approved`, `AttemptStarted`, `AttemptEnded`, `CheckObserved`, `Invalidated`, `Cancelled`. Draft creation là constructor, không phải arbitrary frontend event append.

- [ ] Viết RED tests: assistant completed không thành verified; thiếu check blocked; check fail failed; revision mismatch rejected; stale check không complete; cancel không nhận late success.
- [ ] Viết case reference cho invariant trước khi wiring:

```rust
// Test fixture builders ở work_packet_contract.rs tạo giá trị valid đầy đủ.
let packet = running_packet_with_required_check("python_unittest");
let after = reduce_packet(&packet, &runtime_completed_event(&packet)).unwrap();
assert_ne!(after.status, PacketStatus::Verified);
```

- [ ] Chạy `cargo test -p game-studio-backend --test work_packet_contract`, xác nhận RED đúng invariant, không chỉ syntax error.
- [ ] Implement model/reducer tối thiểu theo spec; helper builders trong test file tạo backend-issued identity để tests không phải dùng timestamps nondeterministic.
- [ ] Rerun cùng command; thêm transition table cases cho interrupted/retry và revision invalidation.

**Exit:** Verified chỉ xuất hiện sau checks đủ/fresh, task terminal successful và không có blocker. Mỗi status có reason code.

## Task 2 — Durable packet journal và recovery

**Create:** `backend/src/work_packet/store.rs`, `backend/tests/work_packet_recovery.rs`.
**Modify:** `backend/src/storage.rs` chỉ để dùng chung confinement/atomic-write/locking primitives; không rewrite session storage.
**Interface:** `PacketStore::load(project_id, packet_id)`, `PacketStore::append(expected_revision, event)` trả packet projection; concrete ID types dùng thống nhất model Task 1. `PacketStore` nhận app-data root đã validate, không nhận arbitrary renderer path.

- [ ] RED: append rồi reopen ra cùng state; duplicate event id không chạy lại; sequence gap/corrupt tail fail closed; incompatible schema giữ source; hai writes cùng expected revision chỉ một thành công.
- [ ] Chạy `cargo test -p game-studio-backend --test work_packet_recovery`.
- [ ] Implement append-before-projection; startup đổi orphan running sang interrupted bằng recovery event, không tự gọi runtime.
- [ ] RED/GREEN thêm crash window: event đã lưu nhưng snapshot chưa cập nhật vẫn replay được; snapshot không được làm mất event đã commit.
- [ ] Kiểm tra session v1/v2 và manual milestones vẫn nguyên semantics bằng `cargo test -p game-studio-backend --test storage_migration --test milestones`.

**Exit:** Restart không mất packet/evidence và không replay mutation; unreadable state được báo BLOCKED/repair-required, không auto-reset.

## Task 3 — Runtime binding, scoped tools và real check evidence

**Create:** `backend/src/work_packet/coordinator.rs`, `backend/src/work_packet/verification.rs`, `backend/tests/work_packet_execution.rs`.
**Modify:** `backend/src/backend.rs`, `backend/src/tool_broker/policy.rs`, `backend/src/tool_broker/receipt.rs`, `backend/src/runtime/provider_chat.rs` nếu test chứng minh history/recovery thiếu.
**Interface:** coordinator `start_work_packet`/`retry_work_packet` bind packet revision → existing session/task; verification nhận backend command receipt và trả `CheckEvidence`, không tin model-generated text.

- [ ] RED: approved file writable; test file/out-of-scope write denied; expected hash mismatch denied; runtime thiếu enforce capability không start strict packet.
- [ ] RED: provider follow-up nhận history từ turn trước; production broker được dùng; không coi adapter no-broker warning là production failure.
- [ ] RED: successful fixture edit + Python check creates fresh evidence; runtime text tự ghi "exit 0" không thể tạo evidence; change-after-check vô hiệu evidence.
- [ ] Chạy `cargo test -p game-studio-backend --test work_packet_execution`.
- [ ] Nối coordinator vào existing task engine; tạo task mới cho retry, giữ attempt trước. Không thêm một process runner khác.
- [ ] Dùng `python_unittest` hiện có; bind executable/argv/cwd/profile identity trong approval. Test scripts cũng là process execution cần policy, không tự auto-allow do tên "test".
- [ ] Chạy check sau runtime quiescence; fingerprint input trước/sau; drift hoặc file chưa biết origin → stale/blocked, không PASS. Profile loại trừ cache/output roots rõ ràng.
- [ ] Failures được nhóm reason: capability unavailable, approval denied/expired, stale preimage, process error, check failure, interrupted. Không auto-retry writes.
- [ ] Rerun focused tests và `cargo test -p game-studio-backend --test provider_chat --test tool_broker_contract --test tool_broker_checks --test tool_broker_files`.

**Exit:** Một fake-provider E2E đi qua đúng production broker tạo diff và check evidence; deny/cancel/drift đều fail closed. Live runtime vẫn gate riêng.

## Task 4 — Native IPC và Work surface dùng được

**Create:** `app/src/features/work-packets/types.ts`, `app/src/features/work-packets/bridge.ts`, `app/src/features/work-packets/WorkPacketPanel.tsx`, `app/src/features/work-packets/WorkPacketPanel.test.tsx`, `app/src/features/work-packets/bridge.test.ts`.
**Modify:** `app/src-tauri/src/lib.rs`, `app/src/App.tsx`, `app/src/panels/AIDock.tsx`, `app/src/panels/StudioWorkflowLauncher.tsx`, `app/src/i18n/en-US.ts`, `app/src/i18n/vi-VN.ts`.
**Interface:** IPC ở contract trên; feature bridge dùng typed invoke hiện có. Panel nhận packet và callbacks, không gọi raw filesystem/network. Host refresh packet từ backend sau normalized task events; reopen gọi `get_work_packet`.

- [ ] RED UI: draft hiện scope/check/runtime; unavailable có lý do; start duplicate bị disable; failed check có retry; cancel không hiện success; reopen hiển thị last attempt; EN/VI parity.
- [ ] Chạy `npm --prefix app test -- src/features/work-packets/WorkPacketPanel.test.tsx src/features/work-packets/bridge.test.ts`.
- [ ] Implement UI theo tuyến Brief → Action/Approval → Changes → Checks/Artifacts. Tái sử dụng Composer, approval card, Changes và Results; không tạo chat shell thứ hai.
- [ ] Nối workflow launcher tạo editable packet draft có acceptance/check selection; giữ planning-only option và không tự start.
- [ ] Không chuyển manual milestone done thành verified. Liên kết packet mới là optional, không ép migrate dữ liệu cũ.
- [ ] Test native command rejects project/packet/revision mismatch, unknown fields, oversized input; add host tests trong `app/src-tauri/src/lib.rs` hoặc module test tách cùng thư mục.
- [ ] GREEN UI commands, `npm --prefix app run typecheck`, `node app/check-i18n.cjs`, `cargo test -p game-studio-desktop`.

**Exit:** End-user không cần nhớ tool names hay đọc JSON để start, approve, xem fail và retry.

## Task 5 — Open results, project context và bounded recovery UX

**Create:** `backend/tests/work_packet_artifacts.rs`.
**Modify:** `backend/src/work_packet/verification.rs`, `backend/src/workspace.rs`, `app/src/panels/SessionResults.tsx`, `app/src/panels/SessionResults.test.tsx`, `app/src/panels/ProjectContextPane.tsx`, `app/src/features/work-packets/WorkPacketPanel.tsx`, bridge/host/i18n do integrator giữ ownership.
**Interface:** `read_packet_artifact(projectId, packetId, evidenceId, artifactId)` chỉ resolve backend-recorded refs, trả bounded text/metadata. Không nhận arbitrary absolute path hoặc mở executable/HTML active content.

- [ ] RED: valid recorded UTF-8 report preview; outside-root/reparse/changed artifact rejected; oversized/binary report có explicit unsupported/truncated state.
- [ ] Chạy `cargo test -p game-studio-backend --test work_packet_artifacts` và `npm --prefix app test -- src/panels/SessionResults.test.tsx`.
- [ ] Implement read-only artifact preview trong existing context pane; nêu artifact missing/stale thay vì dead text link.
- [ ] Interrupted packet hiện preserved evidence và "Retry as new attempt"; yêu cầu approval mới; không có nút resume giả cho runtime không hỗ trợ.
- [ ] GREEN tests; test chuyển project trong lúc tải artifact không rò kết quả project trước.

**Exit:** Người dùng mở được log/report và hiểu cách phục hồi ngay trong app. Image/scene/binary preview ngoài P1.

## Task 6 — Native acceptance, regression và release decision

**Modify:** `app/README.md` và `app/UPSTREAM_PROVENANCE.json` / `app/THIRD_PARTY_NOTICES.md` chỉ nếu có actual upstream reuse. **Artifacts:** `evidence/local/practical-studio-p1/`.

- [ ] Chạy focused checks rồi toàn bộ commands bên dưới; ghi command, cwd, exit, timestamp, source hash, artifact hash. Không lấy kết quả cũ làm mới.
- [ ] Build Windows package nguồn-matched bằng `npm --prefix app run package`; không chạy installer. Nếu executable đang lock, dừng và xin hướng xử lý, không tự kill app người dùng.
- [ ] Sau approval runtime/fixture/chi phí riêng: chạy 3 success runs, failed check→repair, deny, cancel và restart scenarios theo spec §5 bằng packaged executable.
- [ ] Ghi evidence native screenshots + backend receipts; thao tác tự sửa fixture ngoài app làm run không đủ điều kiện success. Restore disposable fixture giữa runs theo manifest.
- [ ] Review source/runtime capability parity: mock PASS và live BLOCKED tách cột; chưa có native evidence thì P1 acceptance BLOCKED.
- [ ] Trình HoaTV review P1 trước khi viết spec chi tiết P2 Unity. Không tự mở P2–P5 và không công bố "full parity".

### Commands (root trừ khi ghi khác)

```text
npm --prefix app test
npm --prefix app run typecheck
npm --prefix app run build
node app/check-i18n.cjs
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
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

Lifecycle audits `check_originality.py` và `catalog_audit.py` theo AGENTS khi handoff; thiếu upstream/model/history giữ BLOCKED. Không chỉnh catalog maturity để che thiếu runtime evidence.

## Self-review và execution handoff

- Spec baseline/corrections → Task 0 và 3; packet contract → Task 1; authority/recovery → Task 2; policy/checks → Task 3; UX/i18n → Task 4–5; acceptance → Task 6.
- No second Goal authority, no generic shell IPC, no automatic commit, no private-project/Unity writes trong P1.
- Restore source/file manifests và project-side mutation receipts độc lập; không dùng source rollback để tuyên bố project đã phục hồi.
- First executable action sau khi duyệt: Task 0 baseline/backup/RED fixture. Nếu preflight không bảo toàn dirty files được, dừng trước edit.
- Duyệt P0/P1 là duyệt phạm vi coding trên fixture có kiểm soát; runtime thật, credentials, project thật, publish và commit/push vẫn có gate riêng.

## Task 7 — Codex-first completion slice (2026-09-13)

**Goal:** Make the installed Codex CLI path observable and usable before expanding Hermes, MCP actions, or multi-agent orchestration.

**Owned scope:** `backend/src/runtime/codex_cli.rs`, `backend/src/backend.rs`, `backend/tests/backend_health.rs`, `app/src/types.ts`, `app/src/components/StatusBar.tsx`, `app/src/panels/BackendPanel.tsx`, `app/src/panels/SettingsPanel.tsx`, `app/src/i18n/en-US.ts`, `app/src/i18n/vi-VN.ts`, plus focused tests.

**Constraints:** probe only `codex --version` through direct argv; do not read auth/config files, send a model prompt, mutate projects, or change provider/MCP behavior. A successful binary probe is `Snapshot`/health availability, not live model acceptance. Preserve the existing `unverified` state for providers and `unavailable` for Hermes.

- [x] Add a bounded direct-process Codex version probe and return `ready` only when the binary starts, exits successfully, and reports a recognizable `codex-cli` version.
- [x] Project the new runtime state consistently through backend health, runtime selector/status bar/settings, with EN/VI parity and disabled send only for `unavailable`.
- [x] Add deterministic tests for recognized, missing, non-zero and malformed probe output without contacting a real provider.
- [x] Run frontend/Rust/governance/package freshness checks and record the observed Codex CLI version separately from live-provider acceptance.

Implementation note: `CodexCliAdapter::probe()` uses direct `Command` argv `--version`, a 3-second timeout, an 8 KiB stdout bound, and recognizes only `codex-cli <version>`. Backend health now reports `ready`/`runtime_ready` when this observation succeeds. Providers remain `unverified`; Hermes remains `unavailable`. No model prompt or auth/config read is part of this probe.

**Exit:** Native app reports whether Codex CLI is installed and can launch; Codex task/session/resume behavior remains unchanged and no live prompt is sent.

### Task 7 continuation verification — 2026-09-13

- **Completed:** Codex JSONL `file_change` records now project into normalized file-change evidence while `reasoning`/`todo_list` records stay silent. Codex work packets use a project-root sandbox contract; provider packets retain per-file broker scope. Completed Codex packets can invoke backend-owned acceptance checks, and scope validation events are accepted at the completed-attempt boundary.
- **Verified:** focused Rust Codex/work-packet/backend-health suites passed (`15 + 12 + 8 + 3` tests); the new end-to-end `codex_packet_completion_can_be_verified_by_a_backend_owned_check` passed. Full `cargo test --workspace --locked`, `cargo fmt --all -- --check`, and `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` passed after a sequential rerun. The first parallel full-test invocation exposed a transient MCP cleanup race and the typed-handler assertion exposed the newly added `verify_work_packet`; both were repaired/confirmed green in the sequential rerun.
- **Verified:** frontend typecheck, focused WorkPacketPanel tests (`16/16`), full Vitest (`33 files / 260 tests`) and Vite build passed. Governance gates passed: resource sync, Python unittest (`1,021 passed / 9 skipped`), validation, routing (`328/328`), secret scan (`0`), policy, external collision (`10/10`) and doctor. Originality audit passed (`1,199` sources); catalog lifecycle audit remains honestly `BLOCKED` for missing Tier-B/behavior/pressure/session-history/KPI evidence.
- **Verified:** Windows package was rebuilt with `npm --prefix app run package`; read-only package smoke inspected the executable, NSIS and MSI without executing/installing them. Fresh hashes are recorded in `evidence/local/codex-first-completion-20260913/package-hashes.json`. `git diff --check` passed.
- **Boundary:** Codex CLI version and fixture/fake-provider paths are local capability evidence only. No auth/config read, live model prompt, installer execution, Unity/private-project mutation, `.research/` mutation, commit or push occurred. Live-provider and clean-machine installer acceptance remain `BLOCKED`.

### Task 7 root-Codex auto-connect continuation — 2026-09-13

- **Startup recovery:** when the newest saved session uses an unusable provider and root Codex probes `ready`, the app preserves the saved session but opens a new-task surface on `codex-cli` instead of reactivating and locking the unusable provider session.
- **New-task routing:** `New Task` applies the same bounded runtime selection rule. The configured default remains authoritative when usable; otherwise a ready root Codex runtime is selected. Hermes remains unavailable and provider behavior is otherwise unchanged.
- **Root executable discovery:** both probe and task start resolve the executable in this order: valid `CODEX_CLI_PATH`, Codex Desktop under `%LOCALAPPDATA%\OpenAI\Codex\bin\*\codex.exe`, npm shim under `%APPDATA%\npm`, then `codex` through `PATH`. No Codex auth or config file is read or copied by the app.
- **Verified local snapshot:** the resolved Codex Desktop executable reports `codex-cli 0.153.4`; the PATH npm shim reports `codex-cli 0.147.0`. `codex exec --help` confirms the direct arguments used by the adapter (`--json`, `--color`, `--sandbox`, `--approve-for-me`, and `-C`) are supported by the resolved desktop binary.
- **Regression verification:** focused startup fallback `1/1`, complete `App.test.tsx` `41/41`, full frontend `33 files / 261 tests`, typecheck, Vite build, Rust workspace, format, Clippy, all deterministic governance gates and originality audit passed fresh. One MCP timing test failed once, then passed focused and in the complete workspace rerun; no out-of-scope MCP change was made.
- **Package verification:** the canonical release executable was locked by the already-running Game Studio PID `19616`, so overwrite remained `BLOCKED` without terminating the user's app. A source-matched alternate target package was built under `evidence/local/codex-root-auto-connect-20260913/target`, passed read-only EXE/NSIS/MSI smoke, and survived a bounded isolated-data launch. No installer was executed.
- **Boundary:** this verifies automatic local root-Codex discovery and selection, not a live model turn. The currently running old binary must be closed before the canonical `target/release` package can be replaced; live model acceptance and clean-machine installation remain `BLOCKED`.
