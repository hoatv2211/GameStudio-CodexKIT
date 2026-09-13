//! Vietnamese display projection for the public GameStudio-CodexKIT skill catalog.
//!
//! Canonical IDs and English frontmatter remain authoritative. This module only
//! supplies backend-owned presentation text for the Vietnamese locale.

const PROJECTIONS: [(&str, &str, &str); 52] = [
    (
        "using-game-studio-skills",
        "Điều phối skill Game Studio",
        "Định tuyến yêu cầu đến workflow GameStudio-CodexKIT phù hợp nhất mà không làm yếu các cổng an toàn và bằng chứng.",
    ),
    (
        "studio-goal-progress",
        "Theo dõi tiến độ mục tiêu Studio",
        "Theo dõi phần trăm tiến độ, khoảng ETA và trạng thái mục tiêu bằng bằng chứng đã được xác minh.",
    ),
    (
        "studio-context-brief",
        "Tóm lược ngữ cảnh Studio",
        "Tạo bản tóm lược ngắn gọn để làm việc, bàn giao hoặc tiếp tục một mục tiêu đang hoạt động.",
    ),
    (
        "studio-project-intake",
        "Tiếp nhận dự án Studio",
        "Thu thập mục tiêu, phạm vi, engine, phiên bản, quyền sở hữu và mức rủi ro trước khi bắt đầu công việc.",
    ),
    (
        "studio-workspace-routing",
        "Định tuyến workspace Studio",
        "Xác định đúng repository, project profile và phạm vi sở hữu khi công việc trải qua nhiều workspace.",
    ),
    (
        "studio-agent-orchestration",
        "Điều phối agent Studio",
        "Phân công agent điều tra, triển khai và xác minh với phạm vi sở hữu rõ ràng và không xung đột.",
    ),
    (
        "safe-project-mutation",
        "Thay đổi dự án an toàn",
        "Quản lý thay đổi dự án bằng dry run, phạm vi giới hạn, bản sao lưu, manifest và hướng dẫn khôi phục.",
    ),
    (
        "code-intelligence-contract",
        "Hợp đồng phân tích mã nguồn",
        "Chuẩn hóa bằng chứng về dependency, call chain, blast radius và kiến trúc từ các nhà cung cấp phân tích mã.",
    ),
    (
        "build-and-runtime-verification",
        "Xác minh build và runtime",
        "Chạy và ghi nhận bằng chứng build, test, khởi động hoặc runtime bằng lệnh, exit code và artifact cụ thể.",
    ),
    (
        "evidence-first-debugging",
        "Gỡ lỗi dựa trên bằng chứng",
        "Tái hiện lỗi, thu thập bằng chứng và xác định nguyên nhân gốc trước khi đề xuất hoặc áp dụng bản sửa.",
    ),
    (
        "studio-handoff",
        "Bàn giao công việc Studio",
        "Tạo điểm tiếp tục bền vững chứa phạm vi, bằng chứng, quyết định, blocker, lệnh và hành động kế tiếp.",
    ),
    (
        "review-swarm",
        "Rà soát song song đa agent",
        "Rà soát một tập thay đổi qua các lane độc lập về mã nguồn, kiến trúc, kiểm thử, an toàn và vận hành.",
    ),
    (
        "bug-hunt-swarm",
        "Săn lỗi song song đa agent",
        "Điều tra song song lỗi chưa rõ nguyên nhân hoặc lỗi liên quan nhiều subsystem rồi hợp nhất bằng chứng.",
    ),
    (
        "game-feature-brainstorming",
        "Động não tính năng game",
        "Khám phá nhiều hướng thiết kế cho tính năng game trước khi chọn phương án để đặc tả.",
    ),
    (
        "game-feature-to-spec",
        "Chuyển tính năng thành đặc tả",
        "Chuyển hướng tính năng đã chọn thành đặc tả có hành vi, ràng buộc và tiêu chí chấp nhận kiểm thử được.",
    ),
    (
        "feature-to-work-packets",
        "Chia tính năng thành gói công việc",
        "Phân rã đặc tả đã duyệt thành các gói công việc có thứ tự, chủ sở hữu, dependency và cổng xác minh.",
    ),
    (
        "skill-authoring-and-audit",
        "Biên soạn và kiểm định skill",
        "Tạo, chỉnh sửa và kiểm định skill của GameStudio-CodexKIT về phạm vi, trigger, provenance và mức trưởng thành.",
    ),
    (
        "studio-project-scaffold",
        "Khởi tạo khung dự án Studio",
        "Khởi tạo, kiểm tra hoặc gỡ khung quản trị GameStudio-CodexKIT trong dự án theo cách có thể hoàn tác.",
    ),
    (
        "multi-service-local-environment-doctor",
        "Chẩn đoán môi trường local đa dịch vụ",
        "Chẩn đoán port, process, dependency, cấu hình và trạng thái của môi trường game local gồm nhiều dịch vụ.",
    ),
    (
        "game-database-migration-safety",
        "Di chuyển cơ sở dữ liệu game an toàn",
        "Lập kế hoạch migration cơ sở dữ liệu game với cô lập instance, kiểm tra danh tính, backup và rollback.",
    ),
    (
        "unity-client-offline-debugging",
        "Gỡ lỗi Unity Client ngoại tuyến",
        "Chẩn đoán Unity Client không thể vào gameplay ngoại tuyến do login, bootstrap hoặc dependency máy chủ.",
    ),
    (
        "unity-ui-rendering-debugging",
        "Gỡ lỗi hiển thị giao diện Unity",
        "Chẩn đoán giao diện Unity bị mất, bị cắt, sai thứ tự hiển thị hoặc nằm sau Canvas khác.",
    ),
    (
        "lua-client-server-contract-audit",
        "Kiểm định hợp đồng Lua client/server",
        "Đối chiếu RPC, protocol table và bản sao sinh tự động giữa Lua client và máy chủ để phát hiện sai lệch.",
    ),
    (
        "localization-authority-audit",
        "Kiểm định nguồn chuẩn bản địa hóa",
        "Kiểm định nguồn chuẩn, key, bản sao sinh tự động, chuỗi thiếu và chuỗi lỗi thời trong hệ thống bản địa hóa.",
    ),
    (
        "unity-asset-guid-meta-audit",
        "Kiểm định GUID và meta asset Unity",
        "Phát hiện GUID trùng, file meta thiếu, tham chiếu lỗi thời và sai lệch import của asset Unity.",
    ),
    (
        "unity-batchmode-build-verification",
        "Xác minh build Unity Batchmode",
        "Xác minh build Unity qua Batchmode, BuildPipeline, Editor.log và cấu hình PlayerSettings bằng bằng chứng cụ thể.",
    ),
    (
        "cpp-server-crash-triage",
        "Phân loại sự cố máy chủ C++",
        "Điều tra có hệ thống sự cố crash, dump, access violation hoặc segmentation fault của máy chủ game C++.",
    ),
    (
        "mmorpg-packet-protocol-review",
        "Rà soát giao thức packet MMORPG",
        "Rà soát tính tương thích wire, manifest protocol và cấu trúc packet giữa máy chủ C++ và Unity Client.",
    ),
    (
        "network-authority-and-exploit-review",
        "Rà soát thẩm quyền mạng và nguy cơ khai thác",
        "Kiểm tra hành động multiplayer nhạy cảm có được máy chủ xác thực và chống giả mạo hoặc khai thác hay không.",
    ),
    (
        "save-data-schema-migration",
        "Di chuyển schema dữ liệu lưu",
        "Thiết kế chuyển đổi có phiên bản cho save file, profile và checkpoint mà không làm mất tiến độ người chơi.",
    ),
    (
        "playtest-evidence",
        "Bằng chứng playtest",
        "Lập kế hoạch và ghi nhận playtest với scenario, bối cảnh người chơi, quan sát và kết quả có thể truy vết.",
    ),
    (
        "game-performance-budget",
        "Ngân sách hiệu năng game",
        "Định nghĩa hoặc rà soát ngân sách frame time, bộ nhớ, tải dữ liệu, mạng, CPU, GPU và allocation.",
    ),
    (
        "economy-source-sink-model",
        "Mô hình nguồn cung và điểm tiêu hao kinh tế game",
        "Mô hình hóa nguồn tạo, điểm tiêu hao, tỷ giá và rủi ro lạm phát của tiền tệ hoặc vật phẩm trong game.",
    ),
    (
        "balance-data-change-review",
        "Rà soát thay đổi dữ liệu cân bằng",
        "Rà soát tác động của thay đổi damage, giá, cooldown, drop rate hoặc progression trước khi phát hành.",
    ),
    (
        "release-candidate-preflight",
        "Kiểm tra trước Release Candidate",
        "Đưa ra quyết định go hoặc no-go cho Release Candidate dựa trên artifact, bằng chứng và blocker bắt buộc.",
    ),
    (
        "store-submission-checklist",
        "Danh sách kiểm tra phát hành lên cửa hàng",
        "Kiểm tra asset, metadata, policy, build và yêu cầu vận hành trước khi gửi game lên storefront.",
    ),
    (
        "liveops-incident-response",
        "Ứng phó sự cố LiveOps",
        "Điều phối ứng phó sự cố dịch vụ game đang vận hành với containment, communication, recovery và hậu kiểm.",
    ),
    (
        "telemetry-event-contract-review",
        "Rà soát hợp đồng sự kiện telemetry",
        "Rà soát tên, ID, thuộc tính, kiểu dữ liệu và phiên bản của sự kiện analytics hoặc telemetry trong game.",
    ),
    (
        "studio-production-planning",
        "Lập kế hoạch sản xuất Studio",
        "Lập kế hoạch milestone game theo lịch, nhân sự, workstream, dependency, rủi ro và cổng quyết định.",
    ),
    (
        "production-risk-and-dependency-review",
        "Rà soát rủi ro và dependency sản xuất",
        "Rà soát critical path, chủ sở hữu, dependency và rủi ro thực thi của một kế hoạch sản xuất.",
    ),
    (
        "level-and-content-design-review",
        "Rà soát thiết kế màn chơi và nội dung",
        "Rà soát flow người chơi, nhịp độ, encounter, khả năng đọc và mục tiêu của màn chơi hoặc content slice.",
    ),
    (
        "narrative-quest-content-contract",
        "Hợp đồng nội dung cốt truyện và nhiệm vụ",
        "Chuẩn hóa quan hệ giữa cốt truyện, quest, hội thoại, objective, state, reward, localization và implementation.",
    ),
    (
        "art-asset-pipeline-preflight",
        "Kiểm tra trước pipeline asset mỹ thuật",
        "Kiểm tra naming, ownership, DCC export, scale, pivot, định dạng và readiness của asset trước khi import.",
    ),
    (
        "animation-rigging-import-audit",
        "Kiểm định nhập animation và rigging",
        "Kiểm định skeleton, rig, skin weight, avatar, retargeting và cấu hình import của animation nhân vật.",
    ),
    (
        "unity-ui-art-and-motion-production",
        "Sản xuất UI, mỹ thuật và chuyển động Unity",
        "Thiết kế và triển khai UI Unity gồm sprite, panel, trạng thái component, HUD và motion có bằng chứng.",
    ),
    (
        "game-screenshot-showcase-and-store-packaging",
        "Đóng gói ảnh game cho showcase và cửa hàng",
        "Chụp, duyệt và đóng gói screenshot gameplay có provenance cho showcase hoặc hồ sơ storefront.",
    ),
    (
        "audio-content-pipeline-review",
        "Rà soát pipeline nội dung âm thanh",
        "Rà soát nhạc, voice, SFX, ambience và middleware từ quyền sở hữu nguồn đến import và runtime.",
    ),
    (
        "qa-test-strategy-and-coverage",
        "Chiến lược kiểm thử và độ bao phủ QA",
        "Xây dựng chiến lược QA và ma trận bao phủ cho milestone hoặc tính năng trên các lớp kiểm thử cần thiết.",
    ),
    (
        "platform-device-compatibility-matrix",
        "Ma trận tương thích nền tảng và thiết bị",
        "Lập ma trận tương thích theo hệ điều hành, phần cứng, GPU, bộ nhớ, input và giới hạn nền tảng.",
    ),
    (
        "load-soak-capacity-verification",
        "Xác minh tải, soak và năng lực hệ thống",
        "Xác minh concurrency, saturation, độ ổn định dài hạn và giới hạn năng lực của dịch vụ game bằng tải có kiểm soát.",
    ),
    (
        "product-analytics-experiment-review",
        "Rà soát thử nghiệm phân tích sản phẩm",
        "Rà soát hypothesis, population, assignment, metric và tiêu chí quyết định của thử nghiệm sản phẩm game.",
    ),
    (
        "liveops-content-rollout-and-rollback",
        "Triển khai và hoàn tác nội dung LiveOps",
        "Lập kế hoạch triển khai nội dung game đang vận hành theo cohort, canary và các ngưỡng hoàn tác có kiểm soát.",
    ),
];

pub(crate) fn project(id: &str, _english_description: &str) -> (String, String) {
    if let Some((_, name, purpose)) = PROJECTIONS.iter().find(|entry| entry.0 == id) {
        return ((*name).to_owned(), (*purpose).to_owned());
    }

    let name = fallback_name(id);
    let purpose = if name == "Skill chưa xác định" {
        "Hỗ trợ một quy trình chưa xác định trong hoạt động phát triển game.".to_owned()
    } else {
        format!("Hỗ trợ quy trình {name} trong hoạt động phát triển game.")
    };
    (name, purpose)
}

fn fallback_name(id: &str) -> String {
    let mut words = Vec::new();
    for raw_token in id.split('-') {
        let token: String = raw_token
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(24)
            .collect();
        if token.is_empty() {
            continue;
        }
        words.push(format_fallback_token(&token));
        if words.len() == 8 {
            break;
        }
    }

    if words.is_empty() {
        return "Skill chưa xác định".to_owned();
    }

    let mut name = words.join(" ");
    if name.len() > 80 {
        name.truncate(80);
        while name.ends_with(' ') {
            name.pop();
        }
    }
    name
}

fn format_fallback_token(token: &str) -> String {
    match token.to_ascii_lowercase().as_str() {
        "ai" => "AI".to_owned(),
        "api" => "API".to_owned(),
        "cpp" => "C++".to_owned(),
        "guid" => "GUID".to_owned(),
        "lua" => "Lua".to_owned(),
        "mcp" => "MCP".to_owned(),
        "mmorpg" => "MMORPG".to_owned(),
        "qa" => "QA".to_owned(),
        "ui" => "UI".to_owned(),
        "unity" => "Unity".to_owned(),
        other => {
            let mut title = String::with_capacity(other.len());
            for (index, character) in other.chars().enumerate() {
                title.push(if index == 0 {
                    character.to_ascii_uppercase()
                } else {
                    character
                });
            }
            title
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{project, PROJECTIONS};
    use std::collections::BTreeSet;

    const CANONICAL_IDS: [&str; 52] = [
        "using-game-studio-skills",
        "studio-goal-progress",
        "studio-context-brief",
        "studio-project-intake",
        "studio-workspace-routing",
        "studio-agent-orchestration",
        "safe-project-mutation",
        "code-intelligence-contract",
        "build-and-runtime-verification",
        "evidence-first-debugging",
        "studio-handoff",
        "review-swarm",
        "bug-hunt-swarm",
        "game-feature-brainstorming",
        "game-feature-to-spec",
        "feature-to-work-packets",
        "skill-authoring-and-audit",
        "studio-project-scaffold",
        "multi-service-local-environment-doctor",
        "game-database-migration-safety",
        "unity-client-offline-debugging",
        "unity-ui-rendering-debugging",
        "lua-client-server-contract-audit",
        "localization-authority-audit",
        "unity-asset-guid-meta-audit",
        "unity-batchmode-build-verification",
        "cpp-server-crash-triage",
        "mmorpg-packet-protocol-review",
        "network-authority-and-exploit-review",
        "save-data-schema-migration",
        "playtest-evidence",
        "game-performance-budget",
        "economy-source-sink-model",
        "balance-data-change-review",
        "release-candidate-preflight",
        "store-submission-checklist",
        "liveops-incident-response",
        "telemetry-event-contract-review",
        "studio-production-planning",
        "production-risk-and-dependency-review",
        "level-and-content-design-review",
        "narrative-quest-content-contract",
        "art-asset-pipeline-preflight",
        "animation-rigging-import-audit",
        "unity-ui-art-and-motion-production",
        "game-screenshot-showcase-and-store-packaging",
        "audio-content-pipeline-review",
        "qa-test-strategy-and-coverage",
        "platform-device-compatibility-matrix",
        "load-soak-capacity-verification",
        "product-analytics-experiment-review",
        "liveops-content-rollout-and-rollback",
    ];

    #[test]
    fn all_current_canonical_ids_have_one_explicit_projection() {
        let projected_ids: BTreeSet<_> = PROJECTIONS.iter().map(|entry| entry.0).collect();

        assert_eq!(PROJECTIONS.len(), CANONICAL_IDS.len());
        assert_eq!(projected_ids.len(), CANONICAL_IDS.len());
        for id in CANONICAL_IDS {
            assert!(projected_ids.contains(id), "missing projection for {id}");
        }
    }

    #[test]
    fn projects_unity_workflow_in_natural_vietnamese() {
        assert_eq!(
            project(
                "unity-ui-rendering-debugging",
                "Use when a Unity UI element is missing.",
            ),
            (
                "Gỡ lỗi hiển thị giao diện Unity".to_owned(),
                "Chẩn đoán giao diện Unity bị mất, bị cắt, sai thứ tự hiển thị hoặc nằm sau Canvas khác.".to_owned(),
            )
        );
    }

    #[test]
    fn projects_backend_server_workflow_in_natural_vietnamese() {
        assert_eq!(
            project(
                "cpp-server-crash-triage",
                "Use when triaging a C++ game server crash.",
            ),
            (
                "Phân loại sự cố máy chủ C++".to_owned(),
                "Điều tra có hệ thống sự cố crash, dump, access violation hoặc segmentation fault của máy chủ game C++.".to_owned(),
            )
        );
    }

    #[test]
    fn projects_governance_workflow_in_natural_vietnamese() {
        assert_eq!(
            project(
                "skill-authoring-and-audit",
                "Use when creating or revising a GameStudio-CodexKIT skill.",
            ),
            (
                "Biên soạn và kiểm định skill".to_owned(),
                "Tạo, chỉnh sửa và kiểm định skill của GameStudio-CodexKIT về phạm vi, trigger, provenance và mức trưởng thành.".to_owned(),
            )
        );
    }

    #[test]
    fn projects_liveops_workflow_in_natural_vietnamese() {
        assert_eq!(
            project(
                "liveops-content-rollout-and-rollback",
                "Use when a live game content update needs a governed rollout.",
            ),
            (
                "Triển khai và hoàn tác nội dung LiveOps".to_owned(),
                "Lập kế hoạch triển khai nội dung game đang vận hành theo cohort, canary và các ngưỡng hoàn tác có kiểm soát.".to_owned(),
            )
        );
    }

    #[test]
    fn unknown_future_id_uses_a_safe_deterministic_fallback() {
        assert_eq!(
            project(
                "unity-lighting-bake-review",
                "Use when reviewing baked lighting.",
            ),
            (
                "Unity Lighting Bake Review".to_owned(),
                "Hỗ trợ quy trình Unity Lighting Bake Review trong hoạt động phát triển game."
                    .to_owned(),
            )
        );
        assert_eq!(
            project("", ""),
            (
                "Skill chưa xác định".to_owned(),
                "Hỗ trợ một quy trình chưa xác định trong hoạt động phát triển game.".to_owned(),
            )
        );
    }
}
