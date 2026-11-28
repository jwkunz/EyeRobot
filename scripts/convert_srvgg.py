#!/usr/bin/env python3
"""Convert a Real-ESRGAN "compact" (SRVGGNetCompact) .pth file to ncnn.

Standard library only: no PyTorch and no pnnx. The checkpoint is read with an
unpickler that refuses every global except the few a tensor dictionary needs.

    python3 -I convert_srvgg.py WEIGHTS.pth OUT_BASE [--scale 4]
"""
import argparse
import collections
import io
import pickle
import struct
import zipfile


class FloatStorage:
    """Stands in for torch.FloatStorage."""


def rebuild_tensor(storage, offset, size, stride, *_):
    expected, step = [], 1
    for n in reversed(size):
        expected.insert(0, step)
        step *= n
    if list(stride) != expected:
        raise ValueError(f"non-contiguous tensor: size {size}, stride {stride}")
    return tuple(size), storage[offset * 4:(offset + step) * 4]


class Unpickler(pickle.Unpickler):
    allowed = {
        ("collections", "OrderedDict"): collections.OrderedDict,
        ("torch", "FloatStorage"): FloatStorage,
        ("torch._utils", "_rebuild_tensor_v2"): rebuild_tensor,
    }

    def __init__(self, data, archive, prefix):
        super().__init__(io.BytesIO(data))
        self.archive, self.prefix = archive, prefix

    def find_class(self, module, name):
        try:
            return self.allowed[(module, name)]
        except KeyError:
            raise pickle.UnpicklingError(f"refusing global {module}.{name}") from None

    def persistent_load(self, pid):
        kind, storage_type, key = pid[:3]
        if kind != "storage" or storage_type is not FloatStorage:
            raise pickle.UnpicklingError(f"unsupported storage {pid[:2]}")
        return self.archive.read(f"{self.prefix}data/{key}")


def load_state(path):
    with zipfile.ZipFile(path) as archive:
        pkl = next(n for n in archive.namelist() if n.endswith("data.pkl"))
        state = Unpickler(archive.read(pkl), archive, pkl[: -len("data.pkl")]).load()
    for key in ("params_ema", "params"):
        if key in state:
            return state[key]
    return state


def convert(weights_path, out_base, scale=4):
    """Write `out_base`.param and `out_base`.bin from a .pth checkpoint."""
    state = load_state(weights_path)
    # body.0 conv, body.1 PReLU, (conv, PReLU) * num_conv, final conv.
    count = 1 + max(int(k.split(".")[1]) for k in state)
    if count % 2 != 1 or len(state) != (count // 2 + 1) * 2 + count // 2:
        raise SystemExit("not an SRVGGNetCompact checkpoint")

    layers = [
        ("Input", "input", [], ["data"], ""),
        ("Split", "split", ["data"], ["data_a", "data_b"], ""),
    ]
    blob = "data_b"
    binary = bytearray()
    for i in range(count):
        out = f"b{i}"
        shape, weight = state[f"body.{i}.weight"]
        if len(shape) == 4:
            out_ch, _, kernel, _ = shape
            _, bias = state[f"body.{i}.bias"]
            params = f"0={out_ch} 1={kernel} 4={kernel // 2} 5=1 6={len(weight) // 4}"
            layers.append(("Convolution", f"conv{i}", [blob], [out], params))
            # A zero flag word marks raw float32 weights; the bias has no flag.
            binary += struct.pack("<I", 0) + weight + bias
        else:
            layers.append(("PReLU", f"prelu{i}", [blob], [out], f"0={shape[0]}"))
            binary += weight
        blob = out

    s = float(scale)
    layers += [
        ("PixelShuffle", "shuffle", [blob], ["shuffled"], f"0={scale}"),
        ("Interp", "nearest", ["data_a"], ["base"], f"0=1 1={s:e} 2={s:e}"),
        ("BinaryOp", "add", ["shuffled", "base"], ["output"], ""),
    ]

    blobs = sum(len(layer[3]) for layer in layers)
    lines = ["7767517", f"{len(layers)} {blobs}"]
    for kind, name, inputs, outputs, params in layers:
        fields = [kind, name, str(len(inputs)), str(len(outputs)), *inputs, *outputs, params]
        lines.append(" ".join(fields).rstrip())

    with open(out_base + ".param", "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    with open(out_base + ".bin", "wb") as f:
        f.write(binary)
    print(f"{out_base}: {len(layers)} layers, {len(binary)} weight bytes")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("weights")
    ap.add_argument("out_base")
    ap.add_argument("--scale", type=int, default=4)
    args = ap.parse_args()
    convert(args.weights, args.out_base, args.scale)


if __name__ == "__main__":
    main()
