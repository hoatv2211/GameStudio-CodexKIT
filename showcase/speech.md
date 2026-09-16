# MOStudio Kit — Speaker Notes

## Slide 1: Khởi đầu từ một dự án MMORPG
Khi bắt đầu một dự án MMORPG, tôi nhận ra mình không làm việc với một codebase duy nhất. Một thay đổi gameplay có thể đi qua Client, Services, Server và Data. Vì vậy, câu hỏi đầu tiên không phải chỉ là viết đoạn code nào, mà là thay đổi này thuộc phạm vi nào, cần chuyên môn nào và kiểm chứng ra sao. Đây là điểm xuất phát của MOStudio Kit.

## Slide 2: Một người không thể mang đủ mọi chiếc mũ senior
Một MMORPG cần nhiều góc nhìn senior. Kiến trúc sư quan tâm đến ranh giới và hợp đồng; client quan tâm trải nghiệm; server quan tâm authority và state; data quan tâm tính nhất quán; QA, security và performance quan tâm rủi ro; production và LiveOps quan tâm khả năng giao hàng và khôi phục. Ý tưởng của tôi không phải là để một AI giả vờ biết tất cả, mà là đưa đúng vấn đề đến đúng góc nhìn.

## Slide 3: Một prompt mở đúng đội hình
Người dùng chỉ cần mô tả outcome bằng ngôn ngữ tự nhiên. Router đọc project context, repository, intent, risk và scope, sau đó chọn workflow hẹp nhất. Việc nhỏ có thể chỉ cần một workflow. Việc chạm nhiều miền mới tách thành các subagent. Cuối cùng, các phát hiện được đưa về một báo cáo chung để người dùng nhìn thấy cả kết luận lẫn giới hạn của nó.

## Slide 4: Chuyên môn được tổ chức theo nhiều lớp
Agent hoặc role trả lời câu hỏi ai chịu trách nhiệm. Skill trả lời phải làm theo quy trình nào, cần điều kiện gì và đầu ra ra sao. Khi cần chuyên sâu hơn, workflow mới nạp references, scripts hoặc templates liên quan. Lớp cuối cùng là evidence: kết quả không chỉ được kể bằng lời, mà cần gắn với lệnh, artifact, exit code hoặc blocker cụ thể.

## Slide 5: MOStudio Kit — một catalog dùng lại được
Từ nhu cầu đó, tôi xây dựng MOStudio Kit, còn repository vẫn là GameStudio-CodexKIT. Tài liệu hiện tại ghi nhận 52 canonical skills, 24 agent roles và 7 installable packs. Phạm vi tập trung vào những phần thường khó phối hợp trong game đang phát triển hoặc đang vận hành: Unity, C++, Lua, MMORPG, database, content, release và LiveOps. Codex và Hermes Agent cùng dựa trên một catalog canonical.

## Slide 6: Một yêu cầu đi qua ba tầng kiểm soát
Tầng một tạo task packet và nói rõ workflow được chọn, còn mơ hồ hay bị block. Tầng hai mới là nơi canonical workflow thực sự thực thi hoặc review. Tầng ba tạo evidence card từ kết quả quan sát được. Tôi cố ý tách ba tầng này để router không thể tự nói rằng mọi việc đã thành công chỉ vì agent trả lời “done”.

## Slide 7: Tin cậy là trạng thái rõ ràng
Bốn nhãn này giúp chúng ta nói chính xác hơn. Verified nghĩa là có bằng chứng đủ cụ thể. Snapshot nghĩa là điều đó được quan sát trong một thời điểm hoặc dự án nhất định. Unverified nghĩa là chưa đủ cơ sở để kết luận. BLOCKED không phải một lỗi cần che đi; đó là trạng thái trung thực khi thiếu runner, quyền, project hoặc điều kiện cần.

## Slide 8: Quyền sửa tăng theo mức rủi ro
Mọi việc bắt đầu từ read-only nếu có thể. Khi rủi ro tăng, yêu cầu cũng tăng: diff, verification, scope, backup, restore path và reviewer. Database, service control, credential, destructive action hoặc publish không được coi là một lệnh bình thường. Dry-run và phê duyệt rõ ràng là một phần của workflow, không phải thủ tục trang trí.

## Slide 9: Dogfood trên một Unity MMORPG thật
Đây là một case study được ghi trong repository, không phải số liệu tôi vừa chạy lại trong buổi trình bày. Run đầu có 205 test passed và 2 skipped; trong phạm vi capture, Han, placeholder và overflow đều bằng không. Run tiếp theo xử lý 32 trên 32 ID và sanitizer đạt 10 trên 10 focused, 34 trên 34 combined. Quan trọng không kém, play-mode re-audit và strict doctor vẫn được ghi BLOCKED khi bằng chứng không tồn tại.

## Slide 10: Beta có bằng chứng — khoảng trống vẫn được giữ nguyên
Adoption document ghi nhận các quan sát local như 659 tests, 6 skipped, 0 failures và routing 328 trên 328. Catalog cũng đã được áp dụng trên một Unity MMORPG ở mức Snapshot. Nhưng runtime matrix, sanitized session KPI và external adoption vẫn chưa đủ bằng chứng. Vì vậy beta ở đây nói về adoption của catalog, không có nghĩa mọi skill hay mọi task đều đã stable.

## Slide 11: Từ catalog đến một studio execution surface
Hướng phát triển tiếp theo là rút ngắn khoảng cách từ mục tiêu đến artifact: chọn project, mô tả việc, xem work packet, duyệt scope và checks, cho runtime chạy rồi mở evidence. Một số phần trong slide là approved design direction, không phải toàn bộ đã được nghiệm thu runtime. Tôi muốn roadmap luôn tách khỏi phần đã có bằng chứng để tránh biến mock hoặc ý tưởng thành lời hứa sản phẩm.

## Slide 12: Bắt đầu bằng một mục tiêu, không cần nhớ tên skill
Để bắt đầu, người dùng chỉ cần cung cấp repository, goal, readable và writable scope, protected paths cùng evidence mong đợi. Router giúp chọn workflow, nhưng người dùng vẫn giữ quyền kiểm soát mutation và approval. Câu chuyện của bộ kit có thể tóm lại như sau: một prompt để mở đúng chuyên môn, và bằng chứng để biết điều gì thực sự đã xảy ra.
