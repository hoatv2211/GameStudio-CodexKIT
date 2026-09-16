from pathlib import Path
from PIL import Image
from reportlab.pdfgen import canvas
from reportlab.lib.utils import ImageReader

base = Path(__file__).resolve().parent
out = base / "mostudio-kit-showcase.pdf"
width, height = 960, 540
pdf = canvas.Canvas(str(out), pagesize=(width, height), pageCompression=1)
slides = sorted((base / "origin_image").glob("slide_*.png"))
for slide in slides:
    with Image.open(slide) as image:
        pdf.drawImage(ImageReader(image.copy()), 0, 0, width=width, height=height,
                      preserveAspectRatio=False, mask="auto")
    pdf.showPage()
pdf.setTitle("MOStudio Kit — Project Showcase")
pdf.setAuthor("MAD Studio")
pdf.save()
print(out)
print(out.stat().st_size)
print(len(slides))
