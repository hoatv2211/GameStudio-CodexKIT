from pathlib import Path
import json

base = Path(__file__).resolve().parent
spec = json.loads((base / 'deck_spec_v2.json').read_text(encoding='utf-8'))
(base / 'prompts_v2').mkdir(exist_ok=True)
(base / 'candidates_v2').mkdir(exist_ok=True)
(base / 'origin_image_v2').mkdir(exist_ok=True)
style = spec['approved_style']; ctx = spec['deck_context']; method = spec['sample_generation_method']
jobs=[]
for s in spec['slides']:
    nn=f"{s['number']:02d}"
    out=f"origin_image_v2/slide_{nn}.png"
    job={'slide_number':s['number'],'title':s['title'],'out':out,'input_images':[{'path':style['reference_image'],'role':'approved rustic sample; style-only reference'}],'sample_generation_method':method,'prompt':{
      'type':'16:9 full-slide PowerPoint image','language':'Vietnamese','canvas':{'aspect_ratio':'16:9','use_full_canvas':True,'slide_number':'do not render'},'style':style,'deck_context':ctx,
      'layout':{'role':s['role'],'composition':s.get('composition','Use a varied composition appropriate to the slide role.'),'variation_rule':'Keep style identity; vary layout by role; do not repeat adjacent layouts.','spacing':'Generous whitespace, exact readable text, no overlap.'},
      'text':{'title':s['title'],'exact_text':s.get('exact_text',[]),'key_points':s.get('key_points',[]),'text_quality':'Render Vietnamese exactly, with correct diacritics and presentation-readable sizing.'},
      'local_context':s.get('local_context',''),'constraints':['Use actual image generation only; no local SVG/HTML/Pillow/PPT rendering.','No watermark or slide number.','No neon, sci-fi HUD, glassmorphism, glossy 3D, or generic corporate dashboard.','Keep historical evidence, illustrative examples and roadmap explicitly distinguished.']}}
    (base/'prompts_v2'/f'slide_{nn}.json').write_text(json.dumps(job,ensure_ascii=False,indent=2),encoding='utf-8')
    jobs.append({'slide_id':f'slide_{nn}','prompt_file':f'prompts_v2/slide_{nn}.json','final_output':out,'status':'accepted' if s.get('reuse_existing') else 'pending','selected_backend':'Codex built-in image-generation tool','sample_generation_method':method})
(base/'slide_jobs_v2.json').write_text(json.dumps({'deck_name':spec['deck_name'],'jobs':jobs},ensure_ascii=False,indent=2),encoding='utf-8')
(base/'slide_run_state_v2.json').write_text(json.dumps({'deck_name':spec['deck_name'],'approved_sample':'slide_01','selected_backend':'Codex built-in image-generation tool','status':'prepared','slides':{j['slide_id']:j['status'] for j in jobs}},ensure_ascii=False,indent=2),encoding='utf-8')
print(f'prepared {len(jobs)} jobs')
