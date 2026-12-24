from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
root = Path(__file__).resolve().parents[1] / "assets"
root.mkdir(exist_ok=True)
img = Image.new("RGBA", (256,256), (0,0,0,0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((8,8,248,248), radius=52, fill=(12,92,190))
d.line([(69,59),(128,38),(187,59),(187,125),(176,162),(153,188),(128,207),(103,188),(80,162),(69,125),(69,59)], fill="white",width=10,joint="curve")
d.line([(99,119),(120,141),(161,94)], fill="white",width=13,joint="curve")
img.save(root/"filesign.ico",sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
img.save(root/"logo.png")
for size in [44,150]:
    img.resize((size,size),Image.Resampling.LANCZOS).save(root/f"logo-{size}.png")
