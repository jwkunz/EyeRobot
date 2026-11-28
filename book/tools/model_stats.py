#!/usr/bin/env python3
"""Count the weights, work and receptive field of the bundled models, straight from
the ncnn files. The table in the book's generator chapter comes from this.

    python3 -I scripts/fetch_deps.py
    python3 -I book/tools/model_stats.py
"""
from pathlib import Path

MODELS = Path(__file__).resolve().parents[2] / "third_party" / "models"


def stats(name):
    lines = (MODELS / f"{name}.param").read_text().split("\n")[2:]
    blobs = {}  # blob name -> (output pixels per input pixel along a side, receptive field)
    weights = macs = convolutions = 0
    final = None
    for line in filter(None, lines):
        kind, _, n_in, n_out, *rest = line.split()
        inputs, outputs = rest[: int(n_in)], rest[int(n_in): int(n_in) + int(n_out)]
        params = dict(p.split("=", 1) for p in rest[int(n_in) + int(n_out):])
        scale = max((blobs[b][0] for b in inputs), default=1)
        field = max((blobs[b][1] for b in inputs), default=1.0)
        if kind == "Convolution":
            size, out_channels, kernel = int(params["6"]), int(params["0"]), int(params["1"])
            weights += size + (out_channels if params.get("5") == "1" else 0)
            macs += size * scale * scale
            convolutions += 1
            # A k×k filter reaches k//2 further each side, in this layer's pixels.
            field += 2 * (kernel // 2) / scale
        elif kind == "PReLU":
            weights += int(params["0"])
        elif kind == "Interp":
            scale *= round(float(params["1"]))
        elif kind == "PixelShuffle":
            scale *= int(params["0"])
        for blob in outputs:
            blobs[blob] = (scale, field)
        final = (scale, field)
    return convolutions, weights, macs, final


for name in ("realesr-animevideov3-x4", "realesr-general-x4v3", "realesrgan-x4plus-anime", "realesrgan-x4plus"):
    convolutions, weights, macs, (scale, field) = stats(name)
    size = (MODELS / f"{name}.bin").stat().st_size
    print(f"{name:26} conv={convolutions:3}  weights={weights / 1e6:6.2f} M  file={size / 1e6:5.1f} MB  "
          f"work={macs / 1e3:8.0f} k MAC per input pixel  12MP={macs * 12e6 / 1e12:7.1f} TMAC  field={field:.0f} px  scale={scale}")
