# MOStudio Kit — Project Showcase

Ngôn ngữ: Tiếng Việt  
Định dạng: 16:9, image-based PowerPoint  
Phong cách đã duyệt: giấy ngà mộc mạc, nét vẽ tay kỹ thuật, xanh rêu–đất nung–ochre, chuyên nghiệp nhưng gần gũi.

## Slide 1 — Khởi đầu từ một dự án MMORPG
- Một thế giới game, nhiều repository, nhiều chuyên môn.
- Một thay đổi gameplay có thể đi xuyên Client, Services, Server và Data.
- Câu hỏi đầu tiên là repo nào, chuyên gia nào và kiểm chứng ra sao.
- Vai trò: origin story / mở đầu.
- Visual: sơ đồ studio notebook giữa bốn repository.

## Slide 2 — Một người không thể mang đủ mọi chiếc mũ senior
- MMORPG cần nhiều góc nhìn: kiến trúc, client, server, data, QA, security, performance, production và LiveOps.
- Mỗi vai trò nhìn cùng một thay đổi theo một rủi ro khác nhau.
- Mục tiêu không phải “một AI biết tất cả”, mà là chọn đúng chuyên môn cho đúng vấn đề.
- Vai trò: problem framing / role constellation.
- Visual: bàn làm việc với các thẻ vai trò senior xoay quanh một work packet.

## Slide 3 — Ý tưởng: một prompt mở đúng đội hình
- Người dùng mô tả mục tiêu bằng ngôn ngữ tự nhiên.
- Router đọc project context, repo, intent, risk và phạm vi.
- Việc đơn giản dùng một workflow; việc đa lĩnh vực mới tách thành các subagent phù hợp.
- Kết quả được tích hợp lại thành một báo cáo chung.
- Vai trò: routing flow.
- Visual: prompt card → router compass → specialist branches → integrated result.

## Slide 4 — Chuyên môn được tổ chức theo nhiều lớp
- Agent/Role trả lời: ai chịu trách nhiệm và đầu ra là gì?
- Skill trả lời: làm theo quy trình nào, ranh giới và tiêu chí kiểm chứng nào?
- References, scripts và templates cung cấp chiều sâu khi cần, thay vì nạp mọi thứ ngay từ đầu.
- Một nguồn sự thật dùng lại cho nhiều dự án và runtime.
- Vai trò: layered architecture.
- Visual: các lớp giấy xếp chồng Role → Skill → Reference/Script/Template → Evidence.

## Slide 5 — MOStudio Kit biến ý tưởng thành một catalog dùng lại được
- Public product: MOStudio Kit; source repository: GameStudio-CodexKIT.
- 52 canonical skills, 24 canonical agent roles và 7 installable packs theo tài liệu repository hiện tại.
- Phạm vi tập trung: Unity, C++, Lua, MMORPG, database, content pipeline, release và LiveOps.
- Codex và Hermes Agent dùng chung canonical workflows.
- Vai trò: product overview.
- Visual: catalog wall với số liệu lớn và bảy pack dạng tab giấy.

## Slide 6 — Một yêu cầu đi qua ba tầng kiểm soát
- Task packet chọn workflow hẹp nhất với trạng thái READY, AMBIGUOUS hoặc BLOCKED.
- Chỉ workflow chuyên biệt mới thực thi hoặc review theo hợp đồng riêng.
- Evidence card ghi kết quả runtime PASS, BLOCKED hoặc FAIL dựa trên quan sát.
- Router không được tự tạo thành công thay cho workflow.
- Vai trò: operating model / three-stage flow.
- Visual: ba trạm liên tiếp Task Packet → Canonical Workflow → Evidence Card.

## Slide 7 — Tin cậy là trạng thái rõ ràng, không phải giọng văn tự tin
- Verified: có lệnh, exit code và artifact phù hợp.
- Snapshot: quan sát đúng tại một thời điểm hoặc dự án cụ thể.
- Unverified: chưa có bằng chứng đủ để kết luận.
- BLOCKED: thiếu runner, project, quyền duyệt hoặc điều kiện cần; không được biến thành PASS.
- Vai trò: evidence language.
- Visual: bốn con dấu/thẻ bằng chứng trên bảng cork/paper.

## Slide 8 — Quyền sửa tăng theo mức rủi ro
- Read-only được ưu tiên trước.
- Low risk cần diff và verification.
- Medium risk cần phạm vi chính xác, backup/manifest, restore path và reviewer.
- High risk, database, service control, credential, destructive hoặc publish cần phê duyệt rõ ràng và dry-run evidence.
- Vai trò: risk staircase.
- Visual: bậc thang an toàn bằng giấy, từ Observe đến Explicit Approval.

## Slide 9 — Dogfood trên một Unity MMORPG thật
- Ca localization yêu cầu xử lý client Unity 6 WebGL, Lua gameplay và nhiều session cùng worktree.
- Run 1: focused localization suites 205 passed, 2 skipped; live UI audit ghi Han=0, placeholder=0, overflow=0 trong phạm vi capture.
- Run 2: batch 32/32 IDs; sanitizer 10/10 focused và 34/34 combined; chuỗi overflow còn preferred width 150 trong widget 160.
- Hai kiểm tra cuối vẫn BLOCKED vì editor mất kết nối và strict doctor gặp artifact ngoài phạm vi được duyệt.
- Vai trò: case study / observed evidence.
- Visual: trước–sau dạng nhật ký công trường, tách Verified và BLOCKED rõ ràng.

## Slide 10 — Hiện trạng: beta có bằng chứng, chưa tô hồng khoảng trống
- Theo adoption document: local deterministic gates ghi 659 tests, 6 skipped, 0 failures; routing 328/328; secret scan 0 findings.
- Catalog đã được áp dụng trên một Unity MMORPG thật ở mức Snapshot; một skill có promotion evidence riêng.
- Runtime matrix Codex/Hermes, sanitized session KPI và external adoption vẫn còn BLOCKED/Unverified theo tài liệu.
- Beta mô tả adoption, không có nghĩa mọi skill hoặc mọi task đều đã được chứng minh.
- Vai trò: status / honest scorecard.
- Visual: scorecard giấy với cột Proven, Observed và Still Open.

## Slide 11 — Từ catalog đến một studio execution surface
- Trải nghiệm đích: chọn project → mô tả việc → xem work packet → duyệt scope/check/diff → runtime thực thi → xem evidence.
- Session được quản lý như task lâu dài: rename, pin, unread, archive, fork và guarded delete trong scope thiết kế đã duyệt.
- Đây là roadmap/approved design direction; không trình bày như toàn bộ đã được nghiệm thu runtime.
- Vai trò: product direction / roadmap.
- Visual: storyboard sáu bước trên giấy; góc riêng “Implemented evidence” và “Direction”.

## Slide 12 — Bắt đầu bằng một mục tiêu, không cần nhớ tên skill
- Cung cấp repository, goal, readable/writable scope, protected paths và evidence mong đợi.
- Router chọn workflow phù hợp; người dùng vẫn kiểm soát mutation và approval.
- Cài qua Codex marketplace hoặc Agent Skills CLI cho Hermes Agent.
- Repository: github.com/hoatv2211/GameStudio-CodexKIT
- Câu kết: “Một prompt để mở đúng chuyên môn — bằng chứng để biết điều gì thực sự đã xảy ra.”
- Vai trò: closing / call to action.
- Visual: tờ prompt ở trái, đường dẫn tới đội chuyên gia và evidence stamp ở phải.
