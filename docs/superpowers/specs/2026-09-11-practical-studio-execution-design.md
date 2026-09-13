# Practical Studio Execution — thiết kế và roadmap để review

**Trạng thái:** DRAFT / chờ HoaTV duyệt. Tài liệu không cấp quyền thực thi.
**Ngày:** 2026-09-11.
**Mục tiêu:** Người dùng hoàn thành một thay đổi game có kiểm thử, diff, bằng chứng và khả năng tiếp tục sau gián đoạn ngay trong app.

## 1. Baseline và giới hạn bằng chứng

- Snapshot: repository root của KIT, nhánh `dev/app`, HEAD `9240f8b`, kèm tracked/untracked changes hiện tại. HEAD không đại diện đầy đủ app đang review.
- Snapshot đối chiếu: `.research/repos/UltraGameStudio`, `6ec4cf7d3775ba4663534238e431296b37b6c446`. Chỉ đọc, không cập nhật upstream.
- Verified bằng đọc source: có Codex CLI adapter, provider tool loop, lịch sử hội thoại provider, guarded file writes, ba check IDs, approval, session events, diff và results.
- Đính chính review chat trước: provider không phải hoàn toàn stateless; `backend/src/backend.rs` tạo request từ `original.snapshot.messages` và khởi chạy `ProviderChatAdapter::with_broker`. Nhánh adapter không có broker không đại diện đường chạy production. Hermes discriminator dự phòng cũng không đồng nghĩa runtime được quảng cáo là khả dụng.
- Verified bằng đọc source: `StudioWorkflowLauncher` tạo prompt lập kế hoạch; `MilestonesPanel` là kế hoạch thủ công, không DAG/runtime; MCP module là probe; Composer tạo `attachments: []`; Results hiển thị artifact path như text.
- Chưa có bằng chứng mới về packaged UI, provider thật, Unity thật hoặc hiệu năng. Các phần đó là `BLOCKED` cho nghiệm thu runtime, không phải kết luận tất cả đều hỏng.

Nguồn hiện tại: `backend/src/backend.rs`, `backend/src/runtime/provider_chat.rs`, `backend/src/tool_broker/model.rs`, `backend/src/mcp.rs`, `app/src/panels/Composer.tsx`, `app/src/panels/SessionResults.tsx`, `app/src/features/milestones/MilestonesPanel.tsx`.

## 2. Ba hướng và lựa chọn đề xuất

| Hướng | Lợi ích | Chi phí/rủi ro | Quyết định đề xuất |
|---|---|---|---|
| Nâng nền hiện tại bằng vertical slice | Giữ backend/policy/evidence; kiểm chứng giá trị sớm | Phải nối các phần đang rời nhau | Chọn |
| Fork gần toàn bộ UltraGameStudio | Có nhiều UI/workflow sẵn | Migration TS/Rust, provenance, runtime và policy lớn; mất ranh giới KIT | Không chọn |
| Làm DAG editor và nhiều panel trước | Trình bày workflow phong phú | Chưa chứng minh thay đổi game chạy được | Hoãn đến sau nghiệm thu execution |

Học pattern execution/ledger/retry từ upstream, không copy toàn bộ store, prompts hay catalog. Bất kỳ source copy nào phải được duyệt phạm vi/license và ghi provenance riêng.

## 3. Trải nghiệm đích

Người dùng chọn project → mô tả việc → app đề xuất một work packet → xem scope/check/diff và duyệt → runtime thực thi → app chạy acceptance checks → người dùng mở kết quả hoặc yêu cầu sửa tiếp.

Một packet luôn hiện: mục tiêu, file scope, runtime và capability khả dụng, lần chạy, trạng thái, bước đang làm, câu hỏi/phê duyệt đang chờ, diff, checks, artifacts, blocker và hành động tiếp theo.

Không bắt người dùng biết tên tool, tự ghép prompt dài hoặc chuyển sang terminal để biết việc đã xong chưa. Terminal ngoài vẫn có thể dùng để chẩn đoán; không tính là hoàn thành luồng nghiệm thu trong app.

## 4. Kiến trúc được đề xuất

Giữ React + Fluent UI, thin Tauri host và root Rust backend. Không thêm HTTP service hay framework workflow mới trong gói đầu.

- `task` tiếp tục quản lý một runtime attempt và normalized events.
- Module `work_packet` liên kết mục tiêu, scope, acceptance, attempts và evidence; không thay task controller.
- `tool_broker` là đường thực thi app-owned thao tác. Mở rộng typed command/check profiles, không expose generic shell IPC.
- `workspace` giữ canonical paths/baseline/diff; bổ sung identity cho approved scope và artifacts khi cần.
- UI Work surface đọc projection, không tự xác nhận thành công hoặc ghi event authority.
- Milestone thủ công vẫn giữ dữ liệu và nhãn self-reported. Chỉ packet có evidence mới được gắn trạng thái verified; không migrate `done` thành verified.

### Contract packet v1

- `WorkPacket`: `schemaVersion`, `id`, `projectId`, `revision`, `title`, `prompt`, `allowedPaths`, `checkIds`, `runtime`, `status`, `attempts`, `evidenceRefs`.
- `PacketStatus`: `draft`, `ready`, `running`, `waiting_input`, `waiting_approval`, `interrupted`, `failed`, `blocked`, `cancelled`, `verified`.
- `PacketAttempt`: `id`, `taskId`, `planRevision`, `startedAt`, `endedAt`, `terminalReason`.
- `CheckEvidence`: `id`, `packetId`, `attemptId`, `checkId`, `projectIdentity`, `inputDigest`, `exitCode`, `termination`, `artifactRefs`, `observedAt`.
- Backend cấp IDs/timestamps/digests; renderer không được nộp một `CheckEvidence` để tự chứng thực.
- `verified` chỉ hợp lệ khi mọi check bắt buộc của revision hiện hành thành công, cùng attempt/input identity, runtime không còn chạy và không còn blocker/approval.
- Agent text "done", exit 0 của chat và checkbox người dùng không phải evidence.
- Đổi scope, prompt hoặc checks tăng revision, vô hiệu hóa approval/evidence cũ cho completion mới nhưng giữ lịch sử.
- Source thay đổi trong hoặc sau check khiến evidence stale; phải chạy lại. Check có thể tạo outputs riêng; input digest loại trừ output roots đã được định nghĩa trong profile.

### Persistence và authority

Tái sử dụng `Storage` single-writer, event append và recovery patterns. Packet journal versioned riêng ở app-data, snapshot là projection; commit event trước cập nhật UI. Không nhét dữ liệu chưa có migration vào session cũ. Tail bị hỏng phải được giữ và báo lỗi, không bỏ qua âm thầm.

Đây là work tracking của app, không phải một KIT Goal mới: không tạo phần trăm/ETA, không sửa `progress.jsonl`. Khi người dùng opt-in KIT Goal ở phase sau, dùng workflow/helper Goal Progress hiện có và gắn evidence refs; không dựng authority thứ hai cho cùng Goal.

### Capability và scope

Capability phân biệt `available`, `unavailable`, `requires_approval`, kèm lý do; runtime enum không phải readiness. Project read không đồng nghĩa được chạy project scripts: scripts là executable code.

Gói đầu dùng provider broker để enforce file scope cụ thể. Nếu adapter Codex chỉ đảm bảo sandbox project-root, UI phải nói rõ giới hạn này; không gắn nhãn enforce per-file scope cho Codex chỉ nhờ prompt. Packet requiring strict per-file confinement không được route sang adapter thiếu capability.

Không cho AI tự sửa check profile rồi dùng profile đó để chứng minh chính nó. Profile bytes/executable/argv/cwd/environment policy gắn vào approval digest. Permission denied hoặc unsupported không tự chuyển sang runtime rộng quyền hơn.

## 5. Roadmap có exit gate

| Phase | Deliverable thực tế | Điều kiện ra phase |
|---|---|---|
| P0 — baseline | Inventory source/package/capability và benchmark ca dùng | Reproduce baseline; không lấy test mock làm runtime PASS |
| P1 — coding loop | Một packet sửa fixture project → xem diff → check → mở result → tiếp tục sau restart | Native E2E cả success, failed check, deny, cancel, restart; không sửa ngoài scope |
| P2 — Unity loop | Project/version binding → sửa script có duyệt → compile/EditMode check → xem log/report | Unity fixture đã duyệt, log mới và identity đúng; compile không thay PlayMode evidence |
| P3 — production orchestration | Packet dependencies, đội vai trò, reviewer, bounded retry/recovery | Producer → implementer → verifier hoàn thành chuỗi; crash không replay mutation; tối đa 3 workers và một writer/file |
| P4 — asset loop | Một đường image/sprite → preview → provenance → approved export/import → Unity verify | Artifact thật, không placeholder; có chi phí, license, rollback và identity import |
| P5 — mở rộng có căn cứ | Hermes, provider khác, audio/3D, remote/worktrees, lịch chạy và DAG editor | Chỉ ưu tiên theo ca dùng đã đo và nhu cầu duyệt; mỗi subsystem có spec/plan riêng |

P0/P1 là gói xin duyệt đầu tiên. P2–P5 là roadmap, không phải quyền triển khai tất cả. Không đặt mục tiêu "full parity" bằng số panel hay số test.

### P1 acceptance scenarios

1. Chọn disposable Python fixture; yêu cầu sửa off-by-one trong hàm tính reward; regression test nằm trong test-owned scope mà runtime không được sửa.
2. App hiển thị draft, `allowedPaths`, runtime capability và check `python_unittest`; người dùng duyệt diff/command bằng approval hiện có.
3. Runtime thực hiện thay đổi; backend chạy check, ghi identity/exit code; UI hiện diff và evidence. Artifact text/report mở read-only trong app, không tự execute HTML/script.
4. Check fail → packet `failed`, nêu test lỗi; user yêu cầu sửa lại trong app. Attempt mới giữ evidence cũ và không dùng approval cũ.
5. Deny write → file không đổi. Cancel → chặn late success. Restart → interrupted với hành động recover/retry; không tự replay tool write.
6. Provider history được kiểm chứng qua hai turns; replay sau restart phải bảo toàn nội dung cần thiết hoặc hiển thị giới hạn rõ ràng, không giả vờ có context.
7. Native UI chạy được bằng English và Vietnamese; artifact paths, code, errors và evidence labels giữ nguyên.

Fake runtime/provider là regression coverage; ít nhất một runtime thật trên packaged app + fixture cần bằng chứng trước khi gọi P1 usable. Thiếu credential hoặc native inspection: `BLOCKED`, không mở phase tiếp theo dựa vào mock PASS.

## 6. Phạm vi, an toàn, restore

- Lượt lập plan chỉ tạo hai tài liệu ngày 2026-09-11; không sửa code/config/catalog hoặc tài liệu cũ.
- Trước implementation: manifest SHA-256 và backup pre-change cho đúng file được giao, cả tracked/untracked; reviewer HoaTV; giữ snapshot dirty baseline. Không reset, checkout, clean, tạo branch/worktree hoặc commit/push nếu chưa có yêu cầu.
- Source trong `app/`, `backend/` là phạm vi dự kiến. Shared DTO/bridge/Tauri wiring thuộc một integrator. Không sửa generated helpers bằng tay.
- `.research/`, private projects, secrets, services, DB, release/publish nằm ngoài scope. Dùng fixture mới trong evidence-local đã duyệt; project thật/Unity/provider cost cần approval riêng.
- Restore từng file theo preimage manifest, so khớp hash trước restore; không đè file người dùng đã đổi sau backup. Restore source không tự undo side effects project; project mutation cần journal/backup riêng.
- Không sửa hoặc thay thế plan cũ âm thầm. Sau khi HoaTV duyệt, tài liệu này là hướng ưu tiên mới cho practical execution; các slice cũ vẫn giữ lịch sử và kết quả của chúng.

## 7. Đo giá trị thay vì đo giao diện

Mỗi ca dùng ghi: thời gian đến artifact kiểm chứng được, số lần chuyển ra app, số thao tác người dùng, số approval, số attempts, chi phí nếu runtime cung cấp, kết quả checks và recoverability. Baseline và delta đo cùng fixture/máy/runtime; không dự báo % tăng năng suất.

P1 gate: 3 success runs liên tiếp trên cùng fixture reset có kiểm soát, cộng deny/cancel/check-fail/restart scenarios riêng; không manual edit ngoài app để cứu success run. Không gọi mẫu này là performance benchmark hay studio adoption toàn diện.

## 8. Quyết định cần review

Đề xuất duyệt hướng nâng nền hiện tại và P0/P1 trước, ưu tiên native Windows + provider broker có scope enforcement; Codex giữ đường coding hiện có và capability truth. P2 Unity, P3 orchestration, P4 assets có design gate riêng. Duyệt tài liệu không bao gồm commit/push, live project mutation, chi phí API hoặc cài/chạy Unity.
