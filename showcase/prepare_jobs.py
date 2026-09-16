import json
from pathlib import Path

base = Path(__file__).resolve().parent
(base / "origin_image").mkdir(exist_ok=True)
(base / "prompts").mkdir(exist_ok=True)
spec = json.loads((base / "deck_spec.json").read_text(encoding="utf-8"))
style = spec["approved_style"]
ctx = spec["deck_context"]
method = spec["sample_generation_method"]
jobs = []

for slide in spec["slides"]:
    nn = f'{slide["number"]:02d}'
    out = f"origin_image/slide_{nn}.png"
    job = {
        "slide_number": slide["number"],
        "title": slide["title"],
        "out": out,
        "input_images": [{
            "path": style["reference_image"],
            "role": "approved sample; style-only reference; do not copy exact layout"
        }],
        "sample_generation_method": method,
        "prompt": {
            "type": "16:9 full-slide PowerPoint image",
            "language": "Vietnamese",
            "canvas": {"aspect_ratio": "16:9", "use_full_canvas": True, "slide_number": "do not render"},
            "style": style,
            "deck_context": ctx,
            "layout": {
                "role": slide["role"],
                "composition": slide.get("composition", "Match the approved sample content and composition."),
                "variation_rule": "Keep the approved visual identity but vary composition by page role.",
                "spacing": "Generous whitespace, crisp hierarchy, no overlap or truncation."
            },
            "text": {
                "title": slide["title"],
                "key_points": slide.get("key_points", []),
                "closing_quote": slide.get("closing_quote"),
                "text_quality": "Render Vietnamese exactly with correct diacritics and readable presentation-sized text."
            },
            "local_context": slide.get("local_context", ""),
            "constraints": [
                "Use actual image generation, not local drawing or programmatic rendering.",
                "No watermark, slide number, or unrelated logo.",
                "No neon, sci-fi HUD, glassmorphism, glossy 3D, or corporate dashboard.",
                "Preserve honest evidence labels and do not present roadmap as verified capability."
            ]
        }
    }
    (base / "prompts" / f"slide_{nn}.json").write_text(json.dumps(job, ensure_ascii=False, indent=2), encoding="utf-8")
    status = "accepted" if slide.get("sample_approved") else "pending"
    jobs.append({
        "slide_id": f"slide_{nn}",
        "prompt_file": f"prompts/slide_{nn}.json",
        "final_output": out,
        "status": status,
        "selected_backend": "Codex built-in image-generation tool",
        "sample_generation_method": method
    })

(base / "slide_jobs.json").write_text(json.dumps({"deck_name": spec["deck_name"], "jobs": jobs}, ensure_ascii=False, indent=2), encoding="utf-8")
(base / "slide_run_state.json").write_text(json.dumps({
    "deck_name": spec["deck_name"],
    "approved_sample": "slide_01",
    "selected_backend": "Codex built-in image-generation tool",
    "status": "generation",
    "slides": {job["slide_id"]: job["status"] for job in jobs}
}, ensure_ascii=False, indent=2), encoding="utf-8")
print(f"prepared {len(jobs)} jobs")
