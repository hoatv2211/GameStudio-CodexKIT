# MOStudio Kit — Product Walkthrough v2

Ngôn ngữ: Tiếng Việt  
Định dạng: 16:9, image-based PowerPoint  
Phong cách: giấy ngà mộc mạc, nét vẽ tay kỹ thuật, xanh rêu–đất nung–ochre.

## Mục tiêu điều chỉnh

Bản v2 giảm tỷ trọng giới thiệu thương hiệu và tăng phần có thể áp dụng ngay:

- 4 slide: nguồn gốc và mô hình sản phẩm.
- 4 slide: cài đặt, setup project và cách viết prompt.
- 4 slide: ví dụ thực tế end-to-end.
- 3 slide: bằng chứng, an toàn và hiện trạng.
- 1 slide: bắt đầu sử dụng.

Tổng cộng: 16 slide.

---

## PHẦN I — VÌ SAO MOStudio KIT TỒN TẠI

### Slide 1 — Khởi đầu từ một dự án MMORPG
- Một thế giới game, nhiều repository: Client, Services, Server và Data.
- Một thay đổi gameplay có thể đi xuyên toàn bộ hệ thống.
- Câu hỏi đầu tiên: repo nào, chuyên gia nào, kiểm chứng ra sao?
- Visual: giữ slide mẫu đã duyệt.

### Slide 2 — Một người không thể mang đủ mọi chiếc mũ senior
- MMORPG cần Architect, Client, Server, Data, QA, Security, Performance, Producer và LiveOps.
- Mỗi vai trò nhìn cùng một thay đổi theo một rủi ro khác nhau.
- Mục tiêu là chọn đúng chuyên môn, không phải để một AI giả vờ biết tất cả.

### Slide 3 — Một prompt mở đúng đội hình
- Người dùng mô tả outcome bằng ngôn ngữ tự nhiên.
- Router đọc project context, repo, intent, risk và scope.
- Chọn workflow hoặc tách thành các subagent phù hợp khi thật sự cần.
- Kết quả được hợp nhất thành một báo cáo chung.

### Slide 4 — Role → Skill → Reference → Evidence
- Role xác định ai chịu trách nhiệm.
- Skill sở hữu quy trình và ranh giới an toàn.
- References, scripts và templates cung cấp chiều sâu khi cần.
- Evidence cho biết điều gì đã thật sự được quan sát.

---

## PHẦN II — CÀI ĐẶT VÀ KÍCH HOẠT

### Slide 5 — MOStudio Kit gồm những gì?
- 52 canonical skills.
- 24 canonical agent roles.
- 7 installable packs.
- Phạm vi: Unity, C++, Lua, MMORPG, database, content pipeline, release và LiveOps.
- Public product: MOStudio Kit; source repository: GameStudio-CodexKIT.

### Slide 6 — Cài đặt cho Codex App / CLI
- Chạy:

```bash
codex plugin marketplace add hoatv2211/GameStudio-CodexKIT
codex
```

- Trong Codex, mở `/plugins`.
- Chọn marketplace **MOStudio Kit** và cài plugin.
- Bắt đầu session mới sau khi cài.
- Không cần clone repository để sử dụng thông thường.
- Visual: terminal card → `/plugins` → MOStudio Kit → new session.

### Slide 7 — Cài đặt cho Hermes Agent
- Chạy:

```bash
npx skills add hoatv2211/GameStudio-CodexKIT -a hermes-agent -g -y
```

- Khởi động session Hermes Agent mới để catalog được nhận diện.
- Codex và Hermes sử dụng cùng canonical workflows, nhưng runtime và bằng chứng vẫn được đánh giá riêng.
- Visual: install command → shared catalog → Hermes session.

### Slide 8 — Kích hoạt trên một project
- Chỉ định repository hoặc workspace root.
- Nêu rõ readable scope và writable scope.
- Liệt kê protected paths hoặc hệ thống không được chạm tới.
- Với multi-repo project, khai báo Client, Services, Server và Data như các route riêng.
- Bắt đầu bằng read-only intake; mutation là một gate riêng.
- Visual: folder tree đa repo và project profile/map.

---

## PHẦN III — CÁCH RA LỆNH

### Slide 9 — Một prompt tốt cần năm thành phần

```text
Repository: D:/Games/MyMMO
Goal: xác định vì sao Unity client không thể vào offline gameplay.
Readable scope: Assets/, ProjectSettings/, Logs/.
Writable scope: none cho đến khi root cause được xác minh.
Do not touch: .env, database, production services, generated localization.
Return: workflow, evidence, commands, exit codes, artifacts và blocker.
```

- Repository / workspace.
- Goal hoặc outcome.
- Scope được đọc và được sửa.
- Protected paths.
- Evidence mong đợi.
- Visual: prompt form có năm trường được đánh dấu.

### Slide 10 — Người dùng không cần nhớ tên skill
- Yêu cầu: “Unity client không thể vào offline mode.”
  - Router → `unity-client-offline-debugging`.
- Yêu cầu: “C++ server crash; đây là stack trace.”
  - Router → `cpp-server-crash-triage`.
- Yêu cầu: “Kiểm tra Lua action có được validate server-side không.”
  - Router → protocol / authority review.
- Yêu cầu: “Chuẩn bị release go/no-go và rollback evidence.”
  - Router → release candidate preflight.
- Visual: bốn prompt card nối tới bốn workflow chuyên biệt.

---

## PHẦN IV — DEMO END-TO-END THỰC TẾ

### Slide 11 — Ví dụ đa repo: lỗi mua vật phẩm

Prompt mẫu:

```text
Project: MyMMO gồm Client/, Services/, Server/ và Data/.
Goal: tìm nguyên nhân người chơi bị trừ tiền nhưng không nhận vật phẩm.
Readable scope: luồng shop client, gateway transaction, server inventory,
item configuration và transaction logs.
Writable scope: none trong lượt điều tra đầu tiên.
Return: timeline giao dịch, contract mismatch, root cause xếp hạng,
đề xuất sửa, regression checks và rollback plan.
```

- Client specialist: kiểm tra request, UI state và retry.
- Services specialist: kiểm tra gateway/idempotency.
- Server specialist: kiểm tra authority và inventory mutation.
- Data specialist: kiểm tra transaction và item configuration.
- Reviewer: tích hợp findings, tìm contradiction và quyết định evidence.

### Slide 12 — Router biến prompt thành work packets
- Packet A: Client request và UI state — read-only.
- Packet B: Gateway transaction/idempotency — read-only.
- Packet C: Server inventory authority — read-only.
- Packet D: Data/config consistency — read-only.
- Integrator chỉ đề xuất mutation sau khi evidence hội tụ.
- Mỗi packet có owner, exact paths, do-not-touch scope, expected artifact và verification.
- Visual: một prompt tách thành bốn work packet rồi hội tụ lại.

### Slide 13 — Đầu ra người dùng thực sự nhận được
- Selected workflow và lý do chọn.
- Ranked findings / hypotheses.
- Files, services và contracts liên quan.
- Commands cùng exit codes.
- Diff hoặc mutation plan trong đúng scope.
- Test/check results và artifact paths.
- `Verified`, `Snapshot`, `Unverified` và `BLOCKED` cho từng claim.
- Restore hoặc rollback path khi có mutation.
- Một next action cụ thể.
- Visual: report folder với evidence card, diff, test log và blocker note.

### Slide 14 — Case study thật: localization trên Unity MMORPG
- Unity 6 WebGL client, Lua gameplay và nhiều session cùng worktree.
- Run 1: 205 tests passed, 2 skipped; capture ghi Han=0, placeholder=0, overflow=0.
- Run 2: batch 32/32 IDs; sanitizer 10/10 focused và 34/34 combined.
- Overflow được chứng minh preferred width 150 trong widget 160.
- Play-mode re-audit và strict doctor vẫn BLOCKED khi evidence không tồn tại.
- Ghi rõ: đây là historical dogfood evidence trong repository, không phải fresh run của deck.

---

## PHẦN V — TẠI SAO CÓ THỂ TIN KẾT QUẢ

### Slide 15 — Evidence và quyền sửa là hai contract bắt buộc
- Verified: có command, exit code và artifact.
- Snapshot: quan sát đúng tại một thời điểm hoặc project cụ thể.
- Unverified: chưa đủ bằng chứng.
- BLOCKED: thiếu runner, project, approval hoặc điều kiện cần; không đổi thành PASS.
- Read-only → Diff + Verify → Backup + Restore + Reviewer → Explicit Approval.
- Visual: bốn evidence stamp đặt cạnh risk staircase.

### Slide 16 — Bắt đầu trong vài phút
- Chọn runtime: Codex hoặc Hermes Agent.
- Chạy một trong hai install command.
- Mở session mới tại project.
- Dùng prompt template năm trường.
- Bắt đầu bằng một vấn đề thật và read-only scope.
- Repository:
  `github.com/hoatv2211/GameStudio-CodexKIT`
- Closing line:
  “Một prompt để mở đúng chuyên môn — bằng chứng để biết điều gì thực sự đã xảy ra.”

---

## Phần được cắt hoặc gộp từ bản v1

- Gộp slide three-stage operating model vào phần output/evidence thay vì dành một slide thiên về kiến trúc nội bộ.
- Gộp evidence labels và risk staircase thành một slide.
- Rút gọn current beta scorecard; chuyển số liệu quan trọng vào case study và chú thích trạng thái.
- Giữ product roadmap ở tài liệu phụ, không để nó chiếm slide chính của product walkthrough.
