# MOStudio Kit Walkthrough v2 — Speaker Notes

## Slide 1: Khởi đầu từ một dự án MMORPG
MOStudio Kit bắt đầu từ một vấn đề rất thực tế: một MMORPG không nằm trong một repository duy nhất. Một thay đổi gameplay có thể chạy xuyên Client, Services, Server và Data. Trước khi viết code, cần biết đúng phạm vi, đúng chuyên môn và cách chứng minh thay đổi an toàn.

## Slide 2: Một người không thể mang đủ mọi chiếc mũ senior
Một dự án như vậy cần nhiều góc nhìn senior. Kiến trúc, client, server, data, QA, security, performance và LiveOps đều nhìn cùng một thay đổi theo các loại rủi ro khác nhau. Mục tiêu của kit không phải để một AI giả vờ biết tất cả, mà để định tuyến đúng công việc đến đúng vai trò.

## Slide 3: Một prompt mở đúng đội hình
Người dùng mô tả outcome bằng ngôn ngữ tự nhiên. Router đọc project context, repository, intent, risk và scope. Công việc đơn giản chỉ dùng một workflow; công việc đa lĩnh vực mới tách thành các subagent. Kết quả cuối cùng hội tụ về một báo cáo chung thay vì các câu trả lời rời rạc.

## Slide 4: Role → Skill → Reference → Evidence
Role xác định ai chịu trách nhiệm. Skill sở hữu quy trình, ranh giới và output contract. References, scripts và templates được nạp dần khi cần đi sâu. Evidence là lớp cuối cùng, cho biết điều gì đã thật sự được quan sát thay vì chỉ dựa vào giọng văn tự tin.

## Slide 5: MOStudio Kit gồm những gì?
Tài liệu repository hiện tại ghi 52 canonical skills, 24 canonical agent roles và 7 installable packs. Catalog tập trung vào Unity, C++, Lua, MMORPG, database, content, release và LiveOps. Tên sản phẩm công khai là MOStudio Kit; repository nguồn vẫn là GameStudio-CodexKIT.

## Slide 6: Cài đặt cho Codex App / CLI
Đối với Codex, trước tiên thêm marketplace bằng dòng lệnh đầu tiên, sau đó mở Codex. Trong giao diện, mở `/plugins`, chọn MOStudio Kit và cài. Hãy bắt đầu session mới sau khi cài để catalog được nhận diện. Với cách dùng thông thường, người dùng không cần clone repository.

## Slide 7: Cài đặt cho Hermes Agent
Đối với Hermes Agent, cài catalog bằng một lệnh `npx skills add`, rồi mở session mới. Codex và Hermes dùng chung canonical workflows, nhưng mỗi runtime vẫn phải tự tạo bằng chứng của mình; việc một runtime đã chạy không tự động chứng minh runtime còn lại.

## Slide 8: Kích hoạt trên một project
Sau khi cài, hãy khai báo workspace root và các miền repository. Quan trọng nhất là phân biệt readable scope, writable scope và protected paths. Với project nhiều repo, Client, Services, Server và Data trở thành các route rõ ràng. Intake đầu tiên nên read-only; quyền mutation được mở ở một gate riêng.

## Slide 9: Một prompt tốt cần năm thành phần
Prompt tốt không cần dài, nhưng cần đủ năm phần: repository, goal, scope, protected paths và evidence mong đợi. Ví dụ này nói rõ agent được đọc gì, chưa được sửa gì, không được chạm vào đâu và phải trả về những artifact nào. Điều đó giúp router chọn workflow chính xác và giảm suy đoán.

## Slide 10: Không cần nhớ tên skill
Người dùng không cần học thuộc catalog. Chỉ cần mô tả vấn đề: client không vào offline mode, server C++ crash, Lua action chưa rõ authority hay release cần go/no-go. Router sẽ chọn workflow hẹp nhất phù hợp với bằng chứng của project.

## Slide 11: Ví dụ đa repo — lỗi mua vật phẩm
Đây là ví dụ minh họa cụ thể. Người chơi đã bị trừ tiền nhưng không nhận vật phẩm. Prompt khai báo bốn repo, readable scope và cấm mutation trong lượt điều tra đầu tiên. Mỗi chuyên gia xem một lát cắt: request và UI state, gateway/idempotency, server authority, transaction và item configuration.

## Slide 12: Router biến prompt thành work packets
Router không chỉ tạo thêm nhiều agent một cách tùy ý. Nó chia công việc thành các packet có owner, exact paths, do-not-touch scope, expected artifact và verification. Các packet read-only có thể chạy độc lập; integrator chỉ đề xuất mutation sau khi evidence hội tụ.

## Slide 13: Đầu ra người dùng thực sự nhận được
Đầu ra không chỉ là một đoạn chat. Người dùng nhận selected workflow, ranked findings, commands và exit codes, diff hoặc mutation plan, tests, artifact paths, evidence labels, restore path và một next action rõ ràng. Mục tiêu là kết quả có thể kiểm tra lại và tiếp tục được.

## Slide 14: Case study thật — localization trên Unity MMORPG
Case study trong repository ghi một Unity 6 WebGL client với Lua gameplay và nhiều session cùng worktree. Các run có số liệu test và audit cụ thể, nhưng những kiểm tra không thể hoàn thành vẫn được giữ BLOCKED. Đây là historical dogfood evidence, không phải một fresh run được tạo bởi deck này.

## Slide 15: Evidence và quyền sửa là hai contract bắt buộc
Evidence nói điều gì đã được quan sát; mutation gate nói agent được phép làm đến đâu. Read-only là điểm bắt đầu. Khi rủi ro tăng, cần diff, verification, backup, restore, reviewer và explicit approval. Thiếu runner, project hoặc approval phải là BLOCKED, không được hợp lý hóa thành PASS.

## Slide 16: Bắt đầu trong vài phút
Quy trình bắt đầu chỉ có năm bước: chọn runtime, cài catalog, khai báo project và scope, mô tả outcome, rồi kiểm tra evidence. Hãy bắt đầu với một vấn đề thật và read-only scope. Tinh thần của MOStudio Kit là một prompt để mở đúng chuyên môn, và bằng chứng để biết điều gì thực sự đã xảy ra.
