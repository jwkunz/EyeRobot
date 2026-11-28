#!/usr/bin/env python3
"""Make the reference pictures that the engine's accuracy test compares with
(requirement E-6). Only needed when a model changes; the results are committed.

    python3 -m venv third_party/venv
    third_party/venv/bin/python -m pip install torch numpy pillow \\
        --index-url https://download.pytorch.org/whl/cpu
    python3 -I scripts/fetch_deps.py
    third_party/venv/bin/python -I scripts/make_references.py

Two independent sources are used:
  * upstream's own program, realesrgan-ncnn-vulkan, for the models it ships
    (needs a Vulkan GPU);
  * PyTorch, running the original weights, for the two converted models and
    their denoise blend.
"""
import subprocess
import tempfile
import zipfile
from pathlib import Path

import numpy as np
import torch
from PIL import Image, ImageDraw
from torch import nn
from torch.nn import functional as F

ROOT = Path(__file__).resolve().parent.parent
THIRD = ROOT / "third_party"
OUT = ROOT / "core" / "engine" / "tests" / "data"
WIDTH, HEIGHT = 64, 48
PAD = 10


def make_input():
    """Gradients, edges, thin lines and grain. Drawn here, so free of rights."""
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    rgb = np.stack([x * 4, y * 5, 200 - x - y], axis=-1).astype(float)
    image = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8))
    draw = ImageDraw.Draw(image)
    draw.ellipse([8, 6, 40, 38], fill=(235, 225, 200))
    draw.ellipse([17, 15, 31, 29], fill=(30, 100, 170))
    draw.polygon([(44, 40), (62, 8), (62, 40)], fill=(25, 25, 30))
    for i in range(0, 64, 4):
        draw.line([(i, 42), (i + 2, 47)], fill=(250, 250, 250))
    grain = np.random.default_rng(1).integers(-6, 7, (HEIGHT, WIDTH, 3))
    pixels = np.clip(np.asarray(image).astype(int) + grain, 0, 255)
    Image.fromarray(pixels.astype(np.uint8)).save(OUT / "input.png")


def upstream(work):
    """Run upstream's program with the same tile size the test uses."""
    bundle = next((THIRD / "cache").glob("realesrgan-ncnn-vulkan-*.zip"))
    program = work / "realesrgan-ncnn-vulkan"
    with zipfile.ZipFile(bundle) as archive:
        program.write_bytes(archive.read("realesrgan-ncnn-vulkan"))
    program.chmod(0o755)
    runs = [("realesrgan-x4plus", "realesrgan-x4plus", 4),
            ("realesrgan-x4plus-anime", "realesrgan-x4plus-anime", 4)]
    runs += [("realesr-animevideov3", f"realesr-animevideov3-x{s}", s) for s in (2, 3, 4)]
    for name, model, scale in runs:
        out = OUT / f"upstream-{model}.png"
        subprocess.run(
            [str(program), "-i", str(OUT / "input.png"), "-o", str(out), "-n", name,
             "-s", str(scale), "-t", "32", "-g", "0", "-m", str(THIRD / "models")],
            cwd=work, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(out.name)


class Compact(nn.Module):
    """SRVGGNetCompact, the network behind the "general x4v3" models."""

    def __init__(self, features=64, convolutions=32, scale=4):
        super().__init__()
        body = [nn.Conv2d(3, features, 3, 1, 1), nn.PReLU(features)]
        for _ in range(convolutions):
            body += [nn.Conv2d(features, features, 3, 1, 1), nn.PReLU(features)]
        body.append(nn.Conv2d(features, 3 * scale * scale, 3, 1, 1))
        self.body = nn.ModuleList(body)
        self.scale = scale

    def forward(self, x):
        out = x
        for layer in self.body:
            out = layer(out)
        base = F.interpolate(x, scale_factor=self.scale, mode="nearest")
        return F.pixel_shuffle(out, self.scale) + base


def weights(name):
    state = torch.load(THIRD / "cache" / f"{name}.pth", map_location="cpu", weights_only=True)
    return state.get("params_ema", state.get("params", state))


def pytorch():
    strong, weak = weights("realesr-general-x4v3"), weights("realesr-general-wdn-x4v3")
    pixels = np.asarray(Image.open(OUT / "input.png").convert("RGB"))
    padded = np.pad(pixels, ((PAD, PAD), (PAD, PAD), (0, 0)), mode="reflect")
    tensor = torch.from_numpy(padded.copy()).permute(2, 0, 1)[None].float() / 255
    for label, share in (("general", 1.0), ("general-wdn", 0.0), ("general-denoise50", 0.5)):
        network = Compact()
        network.load_state_dict({k: share * strong[k] + (1 - share) * weak[k] for k in strong})
        with torch.no_grad():
            result = network.eval()(tensor)[0]
        result = result[:, PAD * 4:-PAD * 4, PAD * 4:-PAD * 4]
        image = (result.clamp(0, 1) * 255).round().byte().permute(1, 2, 0).numpy()
        Image.fromarray(image).save(OUT / f"pytorch-{label}.png")
        print(f"pytorch-{label}.png")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    make_input()
    with tempfile.TemporaryDirectory() as work:
        upstream(Path(work))
    pytorch()


if __name__ == "__main__":
    main()
