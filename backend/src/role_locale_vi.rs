//! Maintained Vietnamese projections for the bounded expert-role catalog.

pub(crate) fn project(
    id: &str,
    english_name: &str,
    english_description: &str,
    english_discipline: Option<&str>,
) -> (String, String, Option<String>) {
    let (name, description, discipline) = match id {
        "investigator" => (
            "Điều tra viên",
            "Khám phá quyền sở hữu và dependency ở chế độ chỉ đọc.",
            "Điều tra mã nguồn",
        ),
        "implementer" => (
            "Kỹ sư triển khai",
            "Triển khai có giới hạn trong một phạm vi ghi được chỉ định rõ.",
            "Triển khai phần mềm",
        ),
        "verifier" => (
            "Kỹ sư xác minh",
            "Xác minh độc lập thay đổi và bằng chứng mà không sửa source sản phẩm.",
            "Xác minh chất lượng",
        ),
        "unity-csharp-client" => (
            "Kỹ sư Unity C# Client",
            "Chuyên về Unity C# client, scene, prefab, UI và hiệu năng.",
            "Kỹ thuật Unity client",
        ),
        "csharp-backend" => (
            "Kỹ sư Backend C#",
            "Chuyên về dịch vụ, job, API và công cụ backend C#/.NET.",
            "Kỹ thuật backend C#",
        ),
        "cpp-game-server" => (
            "Kỹ sư Game Server C++",
            "Chuyên về game server C++ có thẩm quyền, protocol, crash và bộ nhớ.",
            "Kỹ thuật game server C++",
        ),
        "golang-services" => (
            "Kỹ sư dịch vụ Go",
            "Chuyên về dịch vụ Go, gateway, concurrency và observability.",
            "Kỹ thuật dịch vụ Go",
        ),
        "lua-gameplay" => (
            "Kỹ sư gameplay Lua",
            "Chuyên về gameplay Lua, hợp đồng client/server và consumer của config sinh tự động.",
            "Kỹ thuật gameplay Lua",
        ),
        "game-data-engineer" => (
            "Kỹ sư dữ liệu game",
            "Chuyên về schema, migration, pipeline cấu hình và dữ liệu telemetry game.",
            "Kỹ thuật dữ liệu game",
        ),
        "technical-artist" => (
            "Technical Artist",
            "Chuyên về shader, VFX, nhập asset, rendering và pipeline nội dung.",
            "Mỹ thuật kỹ thuật",
        ),
        "ui-motion-artist" => (
            "Nghệ sĩ UI và chuyển động",
            "Chuyên về hình ảnh UI, tích hợp Unity UI và chuyển động vi mô.",
            "Mỹ thuật UI và chuyển động Unity",
        ),
        "game-showcase-capture-producer" => (
            "Nhà sản xuất hình ảnh showcase",
            "Chuyên về chụp PlayMode đã duyệt, bằng chứng bất biến và đóng gói ảnh showcase.",
            "Sản xuất ảnh showcase game",
        ),
        "ui-localization-specialist" => (
            "Chuyên gia bản địa hóa UI",
            "Chuyên về UI prefab, nguồn chuẩn bản địa hóa, font, overflow và accessibility.",
            "Kỹ thuật bản địa hóa UI",
        ),
        "systems-game-designer" => (
            "Nhà thiết kế hệ thống game",
            "Chuyên về kinh tế, progression, cân bằng và thiết kế hệ thống nội dung.",
            "Thiết kế hệ thống game",
        ),
        "qa-automation" => (
            "Kỹ sư tự động hóa QA",
            "Chuyên về unit, integration, PlayMode, browser và bằng chứng hồi quy.",
            "Tự động hóa QA game",
        ),
        "build-release-engineer" => (
            "Kỹ sư build và phát hành",
            "Chuyên về build, CI, đóng gói, rollback và cổng phát hành.",
            "Kỹ thuật build và phát hành",
        ),
        "liveops-sre" => (
            "Kỹ sư LiveOps SRE",
            "Chuyên về sức khỏe runtime, sự cố, giám sát, phục hồi và capacity.",
            "Vận hành trực tiếp và SRE",
        ),
        "game-security-engineer" => (
            "Kỹ sư bảo mật game",
            "Chuyên về thẩm quyền mạng, đường khai thác, secret và trust boundary.",
            "Kỹ thuật bảo mật game",
        ),
        "producer" => (
            "Nhà sản xuất",
            "Chuyên về phạm vi milestone, lịch, nhân sự, dependency, rủi ro và quản trị bàn giao.",
            "Quản lý sản xuất game",
        ),
        "level-content-designer" => (
            "Nhà thiết kế màn chơi và nội dung",
            "Chuyên về bố cục level, nhịp encounter, luồng nhiệm vụ và mật độ nội dung.",
            "Thiết kế màn chơi và nội dung",
        ),
        "narrative-designer" => (
            "Nhà thiết kế narrative",
            "Chuyên về cốt truyện, quest, hội thoại, objective, cinematic và hợp đồng localization.",
            "Thiết kế narrative và quest",
        ),
        "asset-pipeline-specialist" => (
            "Chuyên gia pipeline asset",
            "Chuyên về source art, DCC export, engine import, LOD, collision và compression.",
            "Pipeline asset mỹ thuật",
        ),
        "audio-engineer" => (
            "Kỹ sư âm thanh",
            "Chuyên về nhạc, voice, SFX, middleware, loudness, streaming và bộ nhớ.",
            "Kỹ thuật âm thanh game",
        ),
        "product-analyst" => (
            "Chuyên viên phân tích sản phẩm",
            "Chuyên về metric sản phẩm, thiết kế thử nghiệm, segmentation và guardrail.",
            "Phân tích sản phẩm game",
        ),
        _ => {
            return (
                english_name.to_owned(),
                format!("Vai trò chuyên gia hỗ trợ: {english_description}"),
                english_discipline.map(|value| format!("Chuyên môn: {value}")),
            )
        }
    };
    (
        name.to_owned(),
        description.to_owned(),
        Some(discipline.to_owned()),
    )
}
