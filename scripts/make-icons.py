"""Draws the app's icons from docs/superpowers/specs/brand/khidmat-logo.svg, with Chrome and Pillow.

    uv run --with pillow scripts/make-icons.py

Each size is drawn from the SVG, not shrunk from a bigger picture.
"""
import io, pathlib, shutil, struct, subprocess, tempfile
from PIL import Image

root = pathlib.Path(__file__).resolve().parent.parent
logo, assets = root / "docs/superpowers/specs/brand/khidmat-logo.svg", root / "crates/khidmat-app/assets"
chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe"
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def draw():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp)
        tags, x = "", 0
        for n in sizes:
            tags += f'<img src="{logo.as_uri()}" width="{n}" height="{n}" style="position:absolute;top:0;left:{x}px">'
            x += n
        (tmp / "sheet.html").write_text(f"<!doctype html><body>{tags}", encoding="utf-8")
        shot = tmp / "sheet.png"
        subprocess.run([chrome, "--headless=new", "--disable-gpu", f"--user-data-dir={tmp / 'p'}",
                        "--force-device-scale-factor=1", "--default-background-color=00000000",
                        f"--window-size={x},400", f"--screenshot={shot}", (tmp / "sheet.html").as_uri()],
                       check=True, capture_output=True, timeout=60)
        sheet = Image.open(shot).convert("RGBA")
    images, x = {}, 0
    for n in sizes:
        images[n] = sheet.crop((x, 0, x + n, n))
        x += n
    return images


def png(image):
    out = io.BytesIO()
    image.save(out, "PNG")
    return out.getvalue()


def bmp(image):
    """An .ico's 32-bit BMP frame: header, pixels from the bottom row up, then the 1-bit mask of clear pixels."""
    n = image.width
    pixels = image.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
    clear = pixels.getchannel("A").point(lambda a: 255 if a == 0 else 0).convert("1", dither=Image.Dither.NONE)
    row = (n + 31) // 32 * 4
    mask = b"".join(clear.crop((0, y, n, y + 1)).tobytes().ljust(row, b"\0") for y in range(n))
    return struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0) + pixels.tobytes("raw", "BGRA") + mask


images = draw()
shutil.copyfile(logo, assets / logo.name)
for n in (32, 64):
    (assets / f"logo-{n}.png").write_bytes(png(images[n]))
frames = [png(images[n]) if n == 256 else bmp(images[n]) for n in sizes]
offset, head = 6 + 16 * len(sizes), struct.pack("<HHH", 0, 1, len(sizes))
for n, frame in zip(sizes, frames):
    head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(frame), offset)
    offset += len(frame)
(assets / "khidmat.ico").write_bytes(head + b"".join(frames))
