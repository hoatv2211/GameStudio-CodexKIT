const pptxgen = require('./tools/node_modules/pptxgenjs');
const fs = require('fs');
const path = require('path');
const pptx = new pptxgen();
pptx.layout = 'LAYOUT_WIDE';
pptx.author = 'MAD Studio';
pptx.company = 'MAD Studio';
pptx.subject = 'MOStudio Kit product walkthrough';
pptx.title = 'MOStudio Kit — Product Walkthrough v2';
pptx.lang = 'vi-VN';
pptx.theme = { headFontFace: 'Aptos Display', bodyFontFace: 'Aptos', lang: 'vi-VN' };
pptx.defineSlideMaster({ title:'IMAGE_MASTER', background:{color:'F6F1E7'}, objects:[] });
const notesText = fs.readFileSync(path.join(__dirname,'speech-v2.md'),'utf8');
const notes=[...notesText.matchAll(/## Slide (\d+):[^\n]*\n([\s\S]*?)(?=\n## Slide |$)/g)].map(m=>({n:Number(m[1]),text:m[2].trim()}));
for(let i=1;i<=16;i++){
 const slide=pptx.addSlide('IMAGE_MASTER');
 slide.addImage({path:path.join(__dirname,'origin_image_v2',`slide_${String(i).padStart(2,'0')}.png`),x:0,y:0,w:13.333333,h:7.5});
 const n=notes.find(x=>x.n===i); if(n && typeof slide.addNotes==='function') slide.addNotes(n.text);
}
pptx.writeFile({fileName:path.join(__dirname,'mostudio-kit-walkthrough-v2.pptx')});
