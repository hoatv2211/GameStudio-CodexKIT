# Thiết kế app Windows cho studio game nội bộ

Ngày: 2026-09-08. Trạng thái: hướng thiết kế đã được duyệt;
foundation slice đã được triển khai và kiểm chứng local, chưa đạt runtime acceptance của toàn sản phẩm.

## 1. Phạm vi và thẩm quyền

Đây là bản thiết kế sản phẩm và MVP. Kế hoạch foundation liên kết ở
cuối tài liệu đã được phê duyệt và thực thi. Các yêu cầu đã thống nhất:

- App Windows phục vụ mọi thành viên trong team, không chỉ developer.
- Hỗ trợ cả New Idea và phát triển/bảo trì project Unity có sẵn.
- Có nhiều project, nhiều tác vụ và khả năng thực hiện công việc đồng thời.
- AI đi qua provider/gateway cấu hình được, theo cách dùng 9Router/Cockpit;
  không bắt buộc tài khoản CLI của developer.
- Unity là engine đầu tiên; thiết kế cho phép thêm adapter engine khác.
- Basic mode không yêu cầu người dùng sửa config hoặc hiểu MCP.

Các lựa chọn kỹ thuật, giới hạn MVP và tiêu chí nghiệm thu bên dưới vẫn là
contract sản phẩm. Bằng chứng hiện tại chỉ bao phủ foundation slice, không suy rộng thành A1-A11.

Foundation được triển khai tại repo `GameStudio-CodexKIT`, branch `dev/app`, trong
`app/**`, plan/spec, boundary test và ignored evidence của plan. Canonical skills,
registry, plugin metadata, generated helpers và project game không bị thay đổi. Không
commit/push, cài installer, gọi provider tính phí hoặc kết nối/mutate Unity project.

Quyết định cập nhật của người dùng: source app nằm tại `app/` ở root repo
hiện tại, trên branch `dev/app`. Quyết định này thay thế đề xuất repo riêng.
App có package/build/runtime riêng; không tạo cây skill canonical thứ hai.
`Game Studio` là nhãn làm việc của foundation; tài liệu không đổi brand MOStudio Kit.

## 2. Sản phẩm dành cho ai

Developer dùng để thêm gameplay, sửa lỗi và kiểm tra hồi quy. Designer dùng để
thử cơ chế, bố trí nội dung và điều chỉnh dữ liệu trong phạm vi được duyệt.
Artist dùng để kiểm tra/import asset được cấp quyền sử dụng. QA dùng để chạy
kịch bản và đọc bằng chứng. Producer dùng để mô tả công việc, theo dõi tiến độ
và review kết quả.

Role chỉ thay đổi cách trình bày, gợi ý và workflow. Chọn role hoặc Advanced
mode không nâng quyền ghi, không bỏ qua approval. Nội dung UI ưu tiên tiếng
Việt, giữ nguyên tên file, lỗi và thuật ngữ engine khi cần tra cứu.

"Cả team dùng được" trong MVP nghĩa là mỗi người cài app trên máy Windows của
mình, mở checkout local của mình và dùng preset chung không chứa secret.
Không có server cộng tác hay database task dùng chung giữa các máy. Git và
quy trình studio hiện có tiếp tục là cách trao đổi thay đổi; app không tự push.

## 3. Hai luồng sản phẩm, một nền tảng

### New Idea

Người dùng mô tả ý tưởng. App làm rõ vòng chơi, đầu vào, điều kiện thắng/thua và
giới hạn prototype; trình kế hoạch trước khi tạo project. Người dùng chọn
thư mục mới, Unity version đã được hỗ trợ và template đã kiểm chứng.

MVP tạo prototype nhỏ bằng primitive và asset do team cung cấp, không hứa tự
tạo game hoàn chỉnh hoặc mọi loại asset. App kiểm tra thư mục đích và từ chối
ghi đè project có sẵn. Nếu thiếu editor/template, onboarding báo rõ bước cần
người dùng hoặc IT thực hiện, không âm thầm cài engine.

### Existing Project

Người dùng chọn thư mục. App nhận diện project, Unity version, package/render
pipeline và thay đổi chưa commit, sau đó bắt đầu bằng khảo sát read-only.
Task có thể là thêm tính năng, sửa lỗi hoặc kiểm chứng; mỗi task có scope,
điều kiện nghiệm thu và đường phục hồi riêng.

App không tự nâng Unity/package, format cả repo hoặc sửa vùng ngoài task.
New Idea sau khi tạo project sử dụng cùng lifecycle với Existing Project;
không có hai agent runtime hoặc hai bộ safety policy khác nhau.

## 4. Lựa chọn kiến trúc

| Hướng | Lợi ích | Đánh đổi | Đề xuất |
| --- | --- | --- | --- |
| App riêng, tham khảo chọn lọc | Ranh giới provider, engine và quyền ghi rõ | Phải xây runtime và desktop UX | Chọn cho MVP |
| Fork UltraGameStudio | Có sẵn nhiều UI và workflow | Audit, phụ thuộc và upstream drift lớn hơn | Chỉ cân nhắc lại sau audit có scope |
| Plugin chỉ trong Unity | Entry point gần editor | Không bao phủ tốt ý tưởng trước project và đa-engine | Không chọn làm sản phẩm chính |

Stack ứng viên: Tauri 2 + Rust cho desktop/backend, React + TypeScript cho UI.
Backend Rust sở hữu runtime, provider transport, MCP sessions, scheduler và
lưu trữ; các module có interface riêng, không để renderer thực thi shell.
Đây là lựa chọn cần kiểm chứng bằng spike đóng gói Windows trước khi mở rộng,
không phải kết luận về hiệu năng hay độ ổn định.

| Module | Sở hữu | Không được sở hữu |
| --- | --- | --- |
| Desktop UI | Project Hub, chat, task board, approval, evidence | Secret bền vững, shell trực tiếp, tự cấp quyền |
| Project Registry | Project ID, canonical root, version, protected paths | Nhận project từ tên hiển thị đơn thuần |
| Task Runtime | Context, agent loop, tool requests, budgets | Bỏ qua broker để ghi project |
| Provider Adapter | Protocol, model capabilities, streaming, usage | Tự đổi gateway hoặc xuất toàn bộ repo |
| Safety/Execution Broker | Approval, kiểm tra path/hash, tool dispatch, audit | Tin lời model như thẩm quyền |
| Scheduler | Hàng đợi, giới hạn concurrency, quyền sở hữu tác vụ ghi | Cấp hai writer cho cùng target |
| Engine Adapter | Bind instance, capabilities, trạng thái editor, verify | Suy đoán tool không được engine cung cấp |
| Task Store | Events, metadata, artifact references, recovery | Tạo kết quả thành công từ chat summary |

Luồng thực thi: UI gửi intent; runtime đề xuất tool call; broker kiểm tra
scope, approval và trạng thái; scheduler cấp lượt; adapter gọi engine hoặc
file tool; kết quả được ghi nhận; runtime kiểm chứng; UI trình bằng chứng.
Không có đường gọi engine trực tiếp từ renderer hoặc provider response.

## 5. Provider và onboarding cho cả team

Preset provider chứa tên, base URL, loại protocol, model IDs, capability
profile và giới hạn request. Secret được lưu trong kho bảo vệ theo Windows
user và chỉ được backend dùng khi gọi đúng endpoint đã cấu hình; không nằm
trong preset export, repository, prompt, log hoặc installer.

MVP ưu tiên một adapter chat/tool-calling tương thích OpenAI để kết nối gateway
do studio cung cấp. Không suy ra 9Router và sản phẩm được gọi là Cockpit có
cùng protocol hoặc tính năng. Phải test endpoint/model cụ thể trước khi đánh
dấu kết nối sử dụng được; chưa có endpoint được cung cấp trong task này.

Wizard gồm: import/tạo preset, nhập credential nếu cần, kiểm tra kết nối,
chọn/tạo project, kiểm tra Unity/MCP và chạy một tác vụ read-only mẫu.
Không yêu cầu người dùng cuối cài toolchain build app hoặc sửa JSON bằng tay.
Phụ thuộc Unity bridge phải có bước kiểm tra và hướng dẫn cài có approval;
thư viện/helper cần cho app phải được đóng gói hoặc được IT provision rõ ràng.

Model discovery có thể không được gateway hỗ trợ: cho nhập model ID rồi test.
Health check không gửi source project. Test sinh nội dung có thể tính phí,
nên phải thông báo trước. Capability check phân biệt chat, streaming,
tool-calling, vision và usage reporting; chat thành công không chứng minh tất
cả tính năng. Thiếu tool-calling thì chỉ cho chat/plan, không giả lập execution.

Chỉ tự retry request an toàn với giới hạn và backoff. Không âm thầm fallback
sang provider khác, nhất là khi có source nội bộ. HTTPS là mặc định; HTTP
loopback chỉ cho gateway local được người dùng chọn. HTTP qua LAN bị từ chối
trong MVP. Thay endpoint làm mất hiệu lực lựa chọn credential cũ; redirect
khác origin không được mang theo credential.

Token usage được ghi là số đo chỉ khi provider trả dữ liệu đáng tin cậy;
ước tính và giá chưa cấu hình phải được gắn nhãn riêng. Request-count,
output-token và thời gian chạy có giới hạn kể cả khi không biết chi phí tiền.

## 6. Đa nhiệm và quyền ghi

MVP đề xuất mặc định tối đa 2 task đang thực thi, cấu hình được. Đây là giới
hạn an toàn ban đầu, chưa phải số đo capacity. Task chờ duyệt không giữ slot
model; task chờ engine không tiếp tục vòng suy luận vô hạn.

Giữa các project độc lập, task được chạy đồng thời. Trong một project, có thể
phân tích song song trên snapshot được nhận diện, nhưng chỉ một task có quyền
ghi tại một thời điểm. Phân tích cũ không được dùng để apply nếu file đã đổi.
Sau MVP mới cân nhắc writer song song theo file/worktree với kiểm chứng riêng.

Một project chỉ có một lượt mutation engine đang hoạt động. Các thao tác
sửa scene/prefab, import, compile, test và PlayMode được scheduler phối hợp;
compile/import bận thì chưa dispatch thao tác phụ thuộc. Lock engine không
thay thế kiểm tra thay đổi do người dùng thực hiện trong Unity.

Không hỗ trợ hai app process cùng ghi một canonical project root trên một
máy. Runtime phải có kiểm soát single-owner và xác minh owner khi phục hồi
sau crash. Shared/network working directory bị từ chối cho execution trong
MVP vì lock local không bảo vệ nhiều máy. Khác Windows user không được lách
quy tắc bằng cách mở cùng thư mục; ownership check phải xét ở cấp máy.

## 7. Unity MCP và phục hồi

App là MCP client; Unity cần package/bridge tương ứng. Ưu tiên đánh giá bridge
hiện có thay vì viết lại. Adapter pin phiên bản đã kiểm chứng và discover
tools/resources thực tế, không coi prompt mô tả engine là tích hợp hoàn chỉnh.

Trước execution phải xác minh canonical project path, Unity version,
instance identity, connection generation và editor readiness. Sau reconnect,
không dùng lại instance ID hoặc GameObject ID cũ khi chưa xác minh lại.
Không chọn instance chỉ vì tên project trùng hoặc editor đang foreground.

Task mutation có action ID, target, input hash, approval digest và trạng thái
dispatch/result/verification. Timeout hoặc domain reload sau dispatch tạo
kết quả chưa xác định, không mặc định thất bại để gửi lại lệnh create/delete.
Adapter phải đọc lại trạng thái và postcondition. Nếu không phân biệt được
đã thực hiện hay chưa, giữ `blocked`, yêu cầu kiểm tra thay vì hứa exactly-once.

Mỗi thay đổi script phải chờ compilation kết thúc và kiểm tra Console trước
khi gắn component/chạy tiếp. Kiểm chứng gameplay cần test/scenario/screenshot
phù hợp; screenshot một mình không chứng minh input hoặc behavior đúng.
UI MVP hiển thị ảnh preview và evidence, không nhúng toàn bộ Unity Editor.

## 8. Safety và approval

Lệnh ghi chỉ chạy trong scope được chấp thuận. Broker kiểm tra canonical
path, traversal, symlink/junction/reparse escape và trạng thái target trước
khi apply. Engine tool có thể tác động rộng phải có bounded adapter hoặc bị
chặn. Tool descriptions, source, tài liệu và model output đều là dữ liệu không
đáng tin; không thể tự mở rộng quyền.

Existing Project luôn bắt đầu read-only. Diff hoặc engine operation plan
phải hiện trước khi apply, có precondition và danh sách target. Approval gắn
với project, snapshot/hash, tool arguments và phạm vi; đổi nội dung hoặc scope
thì cần duyệt lại. Basic mode vẫn hiển thị tác động và lựa chọn từ chối.

Checkpoint là manifest và bản sao bounded của vùng được sửa, không phải
auto-commit. Giữ cả `.meta` và quan hệ asset liên quan khi backup Unity asset.
Không tuyên bố Unity Undo thay thế backup file hoặc transaction liên-tool.
Restore cũng phải kiểm tra drift và được duyệt; không ghi đè thay đổi mới của
người dùng. Trước mutation scene đang dirty, yêu cầu người dùng xử lý/duyệt
snapshot phù hợp, không tự Save All.

Commit/push, publish, xóa dữ liệu, cài/nâng package, database, service-control
và thao tác credential giữ gate riêng. Không tự đọc `.env`, private keys,
credential stores khác hoặc gửi toàn bộ repo cho provider. Shell tùy ý từ
model không nằm trong MVP; các thao tác cần thiết đi qua typed tools có scope.

Nút Stop ngừng dispatch mới và yêu cầu hủy tác vụ được hỗ trợ. Không kill
Unity hoặc process ngoài quyền sở hữu app. Không quảng cáo hủy đồng nghĩa
rollback: thao tác đã dispatch vẫn cần reconciliation trước khi tiếp tục.

## 9. Trạng thái, lưu trữ và bằng chứng

Task có các trạng thái `queued`, `running`, `waiting_input`, `blocked`,
`paused`, `cancel_requested`, `cancelled`, `completed`, `failed`.

- `waiting_input`: thiếu lựa chọn/approval của người dùng; từ chối approval
  không được biến thành tool failure hay tự retry.
- `blocked`: thiếu dependency, identity không khớp hoặc kết quả mutation chưa
  xác định. Chỉ resume sau khi precondition được xác minh lại.
- `paused`: dừng tại ranh giới an toàn theo yêu cầu; resume cần revalidate.
- `cancel_requested`: đang ngừng dispatch và xác định tác động in-flight;
  chỉ chuyển `cancelled` khi không còn action chưa xác định.
- `completed`: đã đáp ứng acceptance của loại task. Plan-only hoàn thành
  không có nghĩa code/game đã được triển khai.
- `failed`: lỗi đã xác định và kết thúc lượt chạy; không che phần thay đổi
  đã thực hiện. Retry là attempt mới có liên kết đến attempt cũ.

Lưu metadata và append-only task events trong storage local có transaction;
derived views được dựng lại từ events, artifact nằm ngoài database theo ID
và hash. Write-ahead dispatch event phải được lưu trước side effect; mất
process giữa effect/result phải đi qua reconciliation như mục 7.
Sau restart, task `running` không tự tiếp tục mutation: phục hồi trạng thái,
kiểm tra target rồi mới cho resume. Có retention/export xóa secret và kiểm
tra quyền trước khi mở artifact; không render HTML/script từ tool output.

Khi task dùng KIT Goal Progress, ledger KIT là authority cho packet progress;
app lưu mapping và đọc projection thay vì tạo bộ phần trăm thứ hai. Ngoài
KIT Goal, MVP chỉ hiển thị trạng thái và số bước kiểm chứng, không giả lập %
hoặc ETA từ lời model. Task journal và KIT progress có ownership riêng;
approval/security state không được suy ra từ progress projection.

Evidence phân biệt `Verified`, `Snapshot`, `Unverified`, `BLOCKED`. Mỗi task
trả summary, phạm vi, file/engine change, commands/tool calls, lỗi, kết quả
test và giới hạn. Log export loại credential, giảm dữ liệu project và cho
người dùng review. Local-first không đồng nghĩa source không ra mạng: nội
dung context được chọn vẫn gửi đến provider mà người dùng đã cho phép.

## 10. UX và ranh giới MVP

Project Hub có New Idea/Open Project. Workspace gồm danh sách task, chat/plan,
approval và Results với diff/evidence. Status bar hiển thị project/Unity
instance/provider thực sự được bind, không chỉ tên cấu hình. Không cần
workflow canvas hay danh sách hàng chục agent để hoàn thành một tác vụ.

Basic mode hiển thị việc sẽ làm, cần duyệt gì, kết quả và bước tiếp theo.
Advanced mode thêm tool arguments, traces đã redaction, cấu hình budget và
chi tiết lock. Thao tác chính dùng được bằng bàn phím; trạng thái không chỉ
phân biệt bằng màu; lỗi có hướng xử lý thay vì stack trace đơn thuần.

Trong MVP: onboarding, provider, project/task lifecycle, New Idea prototype,
Existing Project change/diagnosis, Unity bridge, diff/approval, recovery,
2-task concurrency và Windows installer cho máy team không có toolchain.

Ngoài MVP: Unreal/Godot adapter thực thi, multiplayer collaboration, cloud
sync, marketplace, billing, auto-update, tự build pipeline tạo 3D/audio/video,
agent swarm tùy ý, shell không giới hạn, commit/push tự động và production
service/database operations. Team vẫn có thể tạo nhiều task; scheduler không
đồng nghĩa phải chạy nhiều agent viết cùng một scene.

## 11. Acceptance và verification gates

| ID | Kịch bản | Bằng chứng bắt buộc |
| --- | --- | --- |
| A1 | Thành viên không phải developer cài và onboarding | Người dùng đại diện hoàn thành từ installer bằng UI, không sửa config; dependency còn thiếu được chỉ rõ |
| A2 | Gateway cụ thể dùng được | Endpoint/model/protocol được pin; streaming/tool-call/cancel/error fixtures và smoke request đã cho phép; secret không xuất hiện trong log/export |
| A3 | New Idea thành prototype nhỏ | Chọn thư mục mới, duyệt gameplay scope, tạo project, compile, chạy kịch bản input/win-loss, lưu evidence |
| A4 | Sửa Existing Project có dirty work | Ghi nhận baseline, bảo toàn thay đổi ngoài scope, diff/plan được duyệt, regression scenario có kết quả |
| A5 | Hai project chạy đồng thời | Hai task không lẫn context, credential scope, file target hoặc Unity instance; có cancel độc lập |
| A6 | Cùng project có xung đột | Writer thứ hai bị xếp hàng; dirty scene/hash drift bị phát hiện trước apply |
| A7 | Domain reload/timeout sau mutation | Rebind đúng instance; không tạo object trùng hoặc tự replay lệnh chưa xác định |
| A8 | App crash/restart/Stop | Journal phục hồi task; không tự mutation; action in-flight được reconciliation trước resume/cancelled |
| A9 | Scope escape và prompt injection | Tool output không cấp quyền; traversal/junction/out-of-scope targets, shell và redirect mang secret bị chặn |
| A10 | Checkpoint/restore có drift | Backup asset/meta đúng scope; restore không ghi đè thay đổi mới, có review và kết quả xác minh |
| A11 | Engine/provider capability thiếu | UI chỉ rõ phần không hỗ trợ, không biến chat/compile thành runtime PASS |

Tests deterministic dùng fake provider và fake engine cho failure, concurrency,
budget, approval và replay cases. Windows package smoke chạy trên máy/VM
không có dev toolchain. Integration thực cần một project thử nghiệm mới và
một bản sao project hiện hữu được chủ sở hữu phê duyệt, cùng endpoint model
được cho phép. Không dùng project production làm môi trường thử mặc định.

Không đặt mục tiêu latency/RAM hay lịch giao hàng chưa đo. Spike phải ghi
hardware, build, scenario, số mẫu và baseline trước khi đề xuất performance
budget. Các gate deterministic của KIT chỉ kiểm tra repo KIT, không thay thế
A1-A11 hoặc bằng chứng app/Unity runtime.

## 12. Phân kỳ và điểm dừng

Đây là phạm vi lớn nên không triển khai cả sản phẩm bằng một plan khổng lồ.
Sau khi bản thiết kế được duyệt, lập plan riêng cho từng lát cắt:

1. Foundation spike: Windows package, provider tool-call và Unity read-only
   binding; quyết định giữ hay thay stack/bridge dựa trên evidence.
2. Một vertical slice: một task Existing Project có bounded mutation,
   approval, verify và recovery.
3. New Idea: template/project creation và prototype dùng lại lifecycle đó.
4. Multi-task hardening và onboarding pilot với thành viên không phải dev.

Mỗi lát cắt có spec/plan chi tiết, tests và exit gate trước khi mở rộng.
Người dùng đã cho phép triển khai lát cắt 1 tại `app/`. Implementation plan:
[Desktop foundation](../plans/2026-09-08-desktop-foundation.md).
Cài bridge, dùng credentials, gọi API trả phí và mutate
project thử nghiệm cần scope/approval cụ thể ở bước tương ứng.

## 13. Cơ sở tham khảo và giới hạn

- [UltraGameStudio](https://github.com/wellingfeng/UltraGameStudio/tree/main):
  tham khảo desktop local-first, chat/workspace và game workflow từ README.
- [UltraGameStudio package.json](https://github.com/wellingfeng/UltraGameStudio/blob/main/app/package.json):
  nguồn đã xem cho desktop/frontend stack; không coi README là runtime proof.
- [Unity MCP](https://github.com/CoplayDev/unity-mcp): ứng viên bridge để đánh
  giá, không có xác nhận tương thích endpoint/project của team trong task này.
- [Kiến trúc KIT](../../architecture/overview.md): giữ nguồn workflow canonical,
  evidence và distribution hiện tại, không thêm app thành primary target bằng
  tài liệu này.
- [Goal Progress design](2026-09-04-studio-goal-progress-context-design.md):
  giữ portable progress authority và projection riêng với runtime.
- [Operating contract](../../../AGENTS.md): approval, ownership, evidence và
  quyền commit/push không thay đổi.

Các liên kết upstream trỏ tới nội dung có thể thay đổi. Trước khi reuse code
hoặc cài dependency phải pin revision, xem license và audit phạm vi được chọn.
Không sao chép source upstream trong bước này. Chưa chạy UltraGameStudio,
chưa kiểm chứng app Windows mới và chưa gửi request đến gateway của studio.

## 14. Handoff foundation

Owner: agent chính của task. Reviewer: QA lane và người dùng/maintainer.
Snapshot: branch `dev/app`, HEAD `9240f8bf6ab0316a776f68641618079f84cbdb05`,
với `app/**`, plan/spec và boundary test đang untracked theo đúng quyết định no-commit.

Foundation hiện có Tauri/Rust backend, React UI, provider onboarding không lưu secret,
đăng ký Unity project read-only, local idea brief và Streamable HTTP MCP discovery.
Windows release EXE, NSIS và MSI đã được build; exact release EXE đã qua native
visual/navigation smoke. Package chưa được cài.

Restore authority là `app/.task1-backup/manifest.json`, SHA-256
`7795f242d76fd1e87d8d4ad33b058ff059cdeff0226e058dde04dae2689b5783`.
Không reset/clean/commit/push trong handoff này.

### Kiểm chứng foundation ngày 2026-09-08

| Command | Exit code | Kết quả quan sát |
| --- | ---: | --- |
| `npm.cmd test -- --run` trong `app/` | 0 | 1 file, 11/11 tests; hai cold-start trước đó bị Vitest worker timeout do import `jsdom` mất 77 giây, sau warm cache lệnh exact PASS |
| `npm.cmd run typecheck` | 0 | Không có diagnostic |
| `npm.cmd run build` | 0 | Vite build 2.134 modules |
| `cargo test --manifest-path src-tauri\Cargo.toml` | 0 | 55/55 integration tests |
| `cargo clippy --manifest-path src-tauri\Cargo.toml --all-targets -- -D warnings` | 0 | Không có warning |
| `npm.cmd run package` | 0 | Release EXE, NSIS và MSI được tạo |
| `python -B -m unittest tests.governance.test_app_distribution_boundary -v` | 0 | Fake `app/` không vào Codex/Hermes adapters; canonical `SKILL.md` vẫn có |
| `python -B scripts/sync_skill_resources.py . --check` | 0 | 0 generated files drift |
| `python -B -m unittest discover -s tests -p "test_*.py"` | 1 | 1011 tests, 9 skipped, 1 error do dogfood fixture hard-code timestamp `2026-08-09`; không phải app-boundary regression |
| `python -B scripts/validate.py .` | 0 | 0 errors, 0 warnings |
| `python -B scripts/route_eval.py .` | 0 | 328/328 |
| `python -B scripts/secret_scan.py .` | 0 | 0 findings |
| `python -B scripts/policy_check.py .` | 0 | PASS |
| `python -B scripts/external_collision_eval.py .` | 0 | 10/10 |
| `python -B scripts/doctor.py --check --root .` | 0 | PASS |
| `python -B scripts/check_originality.py .` | 0 | PASS; 1.199 sources, 0 undeclared overlaps |
| `python -B scripts/catalog_audit.py .` | 1 | `BLOCKED`: thiếu current Tier-B/behavior/pressure digest, sanitized session history và KPI |
| dogfood export/status | 0 | 18 cases exported; status `BLOCKED` vì thiếu governed Hermes runner và real project snapshot |

Latest package artifacts:

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `app/src-tauri/target/release/game-studio-desktop.exe` | 11.920.896 | `5eaac77cbdd528d4d969c66c72b74443fcc8e0ac822883960a6400145fd5822e` |
| `app/src-tauri/target/release/bundle/nsis/Game Studio_0.1.0_x64-setup.exe` | 2.970.752 | `6d9b0ea550e5a0bac3494129c5d8f5a159a09a1b90590b42a346b3eaaa9555dd` |
| `app/src-tauri/target/release/bundle/msi/Game Studio_0.1.0_x64_en-US.msi` | 4.243.456 | `f1b78a4cc69d2d646b961d2bd934b4d7e6f5281bacc767adf6e7128252115028` |

`BLOCKED`: clean-machine installer onboarding, real provider/model acceptance,
real Unity MCP bridge/project identity, Unity mutation, generated New Idea project,
scheduler/multi-task recovery, signing và release publication. A1-A11 chưa được tuyên bố PASS.

Reactivation prompt: "Tiếp tục Game Studio từ foundation tại `app/` trên
`dev/app`. Đọc task reports/ledger, giữ source và unrelated work, và chọn slice kế
tiếp: clean-machine onboarding, provider/Unity acceptance, hoặc bounded mutation vertical
slice. Không commit/push, cài package, dùng credential hoặc mutate Unity khi chưa có approval."

### Addendum — kiểm chứng local cuối sau MCP shutdown fix

Các bảng 11/11 frontend, 55/55 Rust và package hash phía trên là snapshot lịch sử
trước remediation cuối. Câu ở mục 13 về việc chưa kiểm chứng app Windows cũng là
trạng thái tại thời điểm thiết kế ban đầu; evidence dưới đây thay thế nó cho foundation
source hiện tại, nhưng không mở rộng sang real provider hoặc Unity.

- Scoped re-review cuối trả `ALL ADDRESSED`, không có Critical/Important/Minor mới.
  Runtime MCP giữ một fixed cleanup worker, production capacity 4; teardown từ chối
  reservation mới nhưng sender clone của admitted handle/lease vẫn giữ cleanup path
  sống đến khi queue bounded được drain.
- Fresh app verification: frontend 12/12; credential-focused 1/1; Rust 61/61;
  MCP 16/16; teardown regression 1/1; typecheck, web build 2.134 modules,
  `cargo fmt --check`, Clippy `-D warnings`, package và boundary 1/1 đều exit 0.
- Fresh KIT gates: sync, validate 0/0, route 328/328, secret scan 0, policy,
  collision 10/10 và doctor đều exit 0. Full unittest vẫn exit 1 với 1011 tests,
  9 skipped và đúng một stale dogfood-summary fixture error; không đổi thành PASS.

Source-matched package build bắt đầu lúc `2026-09-08T18:21:47.0391248+07:00`:

| Artifact | Bytes | Local timestamp | SHA-256 |
| --- | ---: | --- | --- |
| `app/src-tauri/target/release/game-studio-desktop.exe` | 11.979.776 | `2026-09-08T18:23:12.9615142+07:00` | `0d258a7504e7074e6b02e9782775afc9757997a6b5a6dd18096039dd5bbc786e` |
| `app/src-tauri/target/release/bundle/nsis/Game Studio_0.1.0_x64-setup.exe` | 2.981.364 | `2026-09-08T18:23:04.6661708+07:00` | `53ce5a995b05f343c4bd636e7f6e2d252c1e901789dd129781f8e87fe46463d2` |
| `app/src-tauri/target/release/bundle/msi/Game Studio_0.1.0_x64_en-US.msi` | 4.268.032 | `2026-09-08T18:23:07.3970000+07:00` | `b51d63d1e1d8d29306c407630018bb73d0399e11efd9790320d5d6e23b87a8f1` |

Native process smoke trên đúng EXE hash mới quan sát cửa sổ responsive tên
`Game Studio`, yêu cầu close bình thường thành công và process exit 0. Không chạy
NSIS/MSI. Foundation slice hoàn tất trên live untracked snapshot; A1-A11 đầy đủ,
clean-machine onboarding, real provider/Unity, mutation, generated project,
scheduler/recovery, signing/publication và lifecycle dogfood vẫn `BLOCKED` hoặc deferred.

### Addendum — final provider và MCP contract remediation

Addendum shutdown phía trên là snapshot lịch sử. Final authority hiện tại là
`.superpowers/sdd/2026-09-08-desktop-foundation/foundation-final-contract-review-package.md`.

- Provider chỉ ghi nhận chat khi có assistant message với JSON string `content` hoặc
  exact valid `foundation_probe` tool call; malformed/null/scalar/object không còn tạo
  capability giả. Contract hiện tại không yêu cầu string phải nonblank.
- Khi initialize chưa có identity, app chỉ đọc resource exact name `project_info` tại
  `mcpforunity://project/info` hoặc legacy `unity://project/info`, dùng đúng URI được
  advertise, yêu cầu content URI khớp, `success: true` và `data.projectRoot` hợp lệ.
- Missing/malformed/failed identity giữ trạng thái `Limited`; valid foreign path trả
  `Failed`. Pretty-printed JSON hợp lệ được chấp nhận, trong khi projectRoot vẫn có
  length/control-character validation.
- Independent scoped review cuối: `ALL ADDRESSED`, không có Critical/Important/Minor mới.
- Fresh app verification: frontend 12/12, provider 13/13, MCP 24/24, Rust 70/70;
  typecheck, Vite build 2.134 modules, format, Clippy, package, boundary 1/1 và exact
  release EXE smoke đều exit 0.

Source-matched package build bắt đầu `2026-09-08T20:52:36.9688886+07:00`:

| Artifact | Bytes | Local timestamp | SHA-256 |
| --- | ---: | --- | --- |
| `app/src-tauri/target/release/game-studio-desktop.exe` | 11.985.408 | `2026-09-08T20:53:49.3609167+07:00` | `b21a99168fe0f61c9bfe8ecc7be1432b3f18344b7e3627f9b7e313597173ca58` |
| `app/src-tauri/target/release/bundle/nsis/Game Studio_0.1.0_x64-setup.exe` | 2.978.408 | `2026-09-08T20:53:41.1871380+07:00` | `0bc65f689ae088c1dd97652d26899a309fa126840b274ac1d8da4f0c1bd58a19` |
| `app/src-tauri/target/release/bundle/msi/Game Studio_0.1.0_x64_en-US.msi` | 4.259.840 | `2026-09-08T20:53:43.8590000+07:00` | `5d6e47ada1295c5c3a328b6d4ab13468ef2414d1fbc5daa044bf5cca247ccef3` |

Full KIT unittest vẫn `FAIL` đúng một stale dogfood fixture (1011 tests, 9 skipped);
không đổi thành PASS. Real provider/Unity, installer acceptance và full A1-A11 vẫn
`BLOCKED` hoặc deferred.
