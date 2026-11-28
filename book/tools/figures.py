#!/usr/bin/env python3
"""Draw the book's pictures and measure the numbers quoted beside them.

Everything starts from a scene drawn here, so the pictures are free of other
people's rights. Upscaling is done by the real `eyerobot` command.

    cargo build --release -p eyerobot-cli
    python3 -m venv third_party/venv && third_party/venv/bin/python -m pip install numpy pillow
    third_party/venv/bin/python -I book/tools/figures.py
"""
import io
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "book" / "src" / "images"
EYEROBOT = ROOT / "target" / "release" / "eyerobot"
WIDTH, HEIGHT, SCALE = 640, 480, 4
rng = np.random.default_rng(2021)


def font(size):
    return ImageFont.load_default(size)


def scene():
    """A landscape with the things super-resolution finds easy and hard: smooth
    gradients, straight edges, fine regular patterns, text and random texture."""
    s = 4  # drawn large, then shrunk, so that edges are anti-aliased
    w, h = WIDTH * s, HEIGHT * s
    y = np.linspace(0, 1, h)[:, None, None]
    sky = (1 - y) * np.array([30, 60, 140]) + y * np.array([250, 180, 140])
    image = Image.fromarray(np.broadcast_to(sky, (h, w, 3)).astype(np.uint8).copy())
    d = ImageDraw.Draw(image)

    def p(*points):
        return [(x * s, y * s) for x, y in points]

    d.ellipse(p((480, 50), (570, 140)), fill=(255, 236, 170))
    d.polygon(p((0, 300), (120, 150), (220, 270), (330, 130), (470, 300)), fill=(80, 90, 120))
    d.polygon(p((260, 300), (450, 180), (640, 290), (640, 320), (260, 320)), fill=(100, 105, 135))
    d.rectangle(p((0, 290), (640, 480)), fill=(70, 120, 60))
    # Grass: random short strokes, texture with no single right answer.
    for _ in range(5000):
        x, yy = rng.uniform(0, 640), rng.uniform(300, 480)
        shade = int(rng.uniform(60, 190))
        d.line(p((x, yy), (x + rng.uniform(-3, 3), yy - rng.uniform(3, 11))), fill=(shade // 2, shade, shade // 3), width=s)
    # A house with bricks and roof lines: regular fine structure.
    d.rectangle(p((70, 270), (230, 390)), fill=(170, 80, 60))
    for row in range(0, 120, 10):
        d.line(p((70, 270 + row), (230, 270 + row)), fill=(220, 200, 185), width=s)
        for col in range((row // 10 % 2) * 11, 160, 22):
            d.line(p((70 + col, 270 + row), (70 + col, 280 + row)), fill=(220, 200, 185), width=s)
    d.polygon(p((55, 272), (150, 200), (245, 272)), fill=(60, 45, 50))
    for i in range(9):
        d.line(p((70 + i * 9, 268 - i * 7), (230 - i * 9, 268 - i * 7)), fill=(120, 95, 95), width=s)
    for left in (90, 175):
        d.rectangle(p((left, 300), (left + 35, 340)), fill=(250, 230, 150), outline=(40, 30, 30), width=2 * s)
        d.line(p((left + 17, 300), (left + 17, 340)), fill=(40, 30, 30), width=s)
        d.line(p((left, 320), (left + 35, 320)), fill=(40, 30, 30), width=s)
    # A sign with text.
    d.rectangle(p((300, 330), (560, 420)), fill=(245, 245, 235), outline=(40, 40, 40), width=3 * s)
    d.text((318 * s, 338 * s), "EYEROBOT", font=font(36 * s), fill=(20, 20, 60))
    d.text((320 * s, 380 * s), "super-resolution 1234", font=font(20 * s), fill=(140, 30, 30))
    # A fence: closely spaced lines.
    for x in range(260, 640, 12):
        d.rectangle(p((x, 430), (x + 5, 470)), fill=(230, 225, 210))
    d.line(p((258, 442), (640, 442)), fill=(200, 195, 180), width=3 * s)
    return image.resize((WIDTH, HEIGHT), Image.LANCZOS)


def noisy(image, sigma):
    a = np.asarray(image).astype(float)
    return Image.fromarray(np.clip(a + rng.normal(0, sigma, a.shape), 0, 255).astype(np.uint8))


def jpeg(image, quality):
    buffer = io.BytesIO()
    image.save(buffer, "JPEG", quality=quality)
    return Image.open(io.BytesIO(buffer.getvalue())).convert("RGB")


def lowpass(image, cutoff):
    """An ideal ("sinc") low-pass filter: drop every frequency above `cutoff`
    radians per pixel."""
    a = np.asarray(image).astype(float)
    pad = 32
    a = np.pad(a, ((pad, pad), (pad, pad), (0, 0)), mode="reflect")
    fy = np.fft.fftfreq(a.shape[0]) * 2 * np.pi
    fx = np.fft.fftfreq(a.shape[1]) * 2 * np.pi
    keep = np.hypot(*np.meshgrid(fx, fy)) <= cutoff
    out = np.real(np.fft.ifft2(np.fft.fft2(a, axes=(0, 1)) * keep[:, :, None], axes=(0, 1)))
    return Image.fromarray(np.clip(out[pad:-pad, pad:-pad], 0, 255).astype(np.uint8))


def psnr(a, b):
    mse = np.mean((np.asarray(a, dtype=float) - np.asarray(b, dtype=float)) ** 2)
    return 10 * np.log10(255 ** 2 / mse)


def enhance(image, model, work, denoise=0.5):
    source = work / "in.png"
    image.save(source)
    out = work / f"out-{model}-{denoise}"
    subprocess.run([str(EYEROBOT), "enhance", str(source), "-m", model, "-d", str(denoise),
                    "-o", str(out), "--device", "cpu"], check=True, capture_output=True)
    return Image.open(next(out.glob("*.png"))).convert("RGB")


def panel(items, box, zoom, columns, path):
    """Crops `box` (in full-size coordinates) from each picture and lays them out
    with captions. Small pictures are enlarged without smoothing."""
    width, height = (box[2] - box[0]) * zoom, (box[3] - box[1]) * zoom
    rows = (len(items) + columns - 1) // columns
    sheet = Image.new("RGB", (columns * (width + 8) + 8, rows * (height + 34) + 8), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    for i, (caption, image) in enumerate(items):
        ratio = image.width / WIDTH
        crop = image.crop(tuple(round(v * ratio) for v in box)).resize((width, height), Image.NEAREST)
        x, y = 8 + (i % columns) * (width + 8), 8 + (i // columns) * (height + 34)
        sheet.paste(crop, (x, y + 24))
        d.text((x + 2, y + 3), caption, font=font(16), fill=(20, 20, 20))
    sheet.save(path, optimize=True)
    print(path.relative_to(ROOT))


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    truth = scene()
    truth.save(OUT / "scene.png", optimize=True)
    small = (WIDTH // SCALE, HEIGHT // SCALE)

    # The textbook case: only bicubic downsampling.
    clean = truth.resize(small, Image.BICUBIC)
    # A second-order degradation, with fixed settings so the book can state them.
    blurred = truth.filter(ImageFilter.GaussianBlur(1.2))
    shrunk = blurred.resize(small, Image.BILINEAR)
    grain = noisy(shrunk, 7)
    first = jpeg(grain, 55)
    second = jpeg(noisy(first.filter(ImageFilter.GaussianBlur(0.4)), 3), 75)
    worn = second

    sign = (300, 326, 460, 426)
    panel([("1. original", truth), ("2. blur", blurred), ("3. downscale x4", shrunk),
           ("4. noise", grain), ("5. JPEG 55", first), ("6. second pass", second)],
          sign, 3, 3, OUT / "degradation.png")
    panel([("original", truth), ("cut-off pi/3", lowpass(truth, np.pi / 3)), ("cut-off pi/5", lowpass(truth, np.pi / 5))],
          sign, 3, 3, OUT / "ringing.png")

    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        for label, low in (("clean", clean), ("worn", worn)):
            results = {
                "nearest": low.resize((WIDTH, HEIGHT), Image.NEAREST),
                "bicubic": low.resize((WIDTH, HEIGHT), Image.BICUBIC),
            }
            for model in ("general", "anime-video", "anime", "photo"):
                results[model] = enhance(low, model, work)
            print(f"PSNR, {label} input:", {k: round(float(psnr(v, truth)), 2) for k, v in results.items()})
            items = [("input (nearest)", results["nearest"]), ("bicubic", results["bicubic"]),
                     ("general", results["general"]), ("anime", results["anime"]),
                     ("photo (x4plus)", results["photo"]), ("original", truth)]
            panel(items, sign, 3, 3, OUT / f"compare-{label}-sign.png")
            panel(items, (80, 220, 200, 320), 3, 3, OUT / f"compare-{label}-house.png")
        strengths = [(f"denoise {d}", enhance(worn, "general", work, d)) for d in (0.0, 0.5, 1.0)]
        panel(strengths, (60, 330, 220, 430), 3, 3, OUT / "denoise.png")
        print("PSNR by denoise:", {k: round(float(psnr(v, truth)), 2) for k, v in strengths})

    # A low-quality "photo" for the screenshots.
    worn.resize((320, 240), Image.BICUBIC).save(OUT.parent.parent / "tools" / "sample.jpg", quality=80)


if __name__ == "__main__":
    main()
