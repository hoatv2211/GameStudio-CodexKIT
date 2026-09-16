const pptxgen = require('./tools/node_modules/pptxgenjs');
const fs = require('fs');
const path = require('path');
const pptx = new pptxgen();
pptx.layout = 'LAYOUT_WIDE';
pptx.author = 'MAD Studio';
pptx.company = 'MAD Studio';
pptx.subject = 'MOStudio Kit project showcase';
pptx.title = 'MOStudio Kit — Project Showcase';
pptx.lang = 'vi-VN';
pptx.theme = { headFontFace: 'Aptos Display', bodyFontFace: 'Aptos', lang: 'vi-VN' };
pptx.defineSlideMaster({
  title: 'IMAGE_MASTER',
  background: { color: 'F6F1E7' },
  objects: []
});
const dir = __dirname;
const notesText = fs.readFileSync(path.join(dir, 'speech.md'), 'utf8');
const notes = [...notesText.matchAll(/## Slide (\d+):[^\n]*\n\n([\s\S]*?)(?=\n## Slide |$)/g)].map(m => ({n:Number(m[1]), text:m[2].trim()}));
for (let i=1; i<=12; i++) {
  const slide = pptx.addSlide('IMAGE_MASTER');
  const img = path.join(dir, 'origin_image', `slide_${String(i).padStart(2,'0')}.png`);
  slide.addImage({ path: img, x:0, y:0, w:13.333333, h:7.5 });
  const n = notes.find(x=>x.n===i);
  if (n && typeof slide.addNotes === 'function') slide.addNotes(n.text);
}
pptx.writeFile({ fileName: path.join(dir, 'mostudio-kit-showcase.pptx') });
