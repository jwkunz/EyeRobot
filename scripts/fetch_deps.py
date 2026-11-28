#!/usr/bin/env python3
"""Fetch what a build needs into third_party/: prebuilt ncnn and the models.

Everything is pinned by SHA-256. Standard library only.

    python3 -I scripts/fetch_deps.py                 ncnn for this machine, and the models
    python3 -I scripts/fetch_deps.py android-arm64   ncnn for the named targets, and the models
"""
import hashlib
import importlib.util
import json
import platform
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
THIRD = ROOT / "third_party"
CACHE = THIRD / "cache"

NCNN_VERSION = "20261020"
NCNN_URL = f"https://github.com/Tencent/ncnn/releases/download/{NCNN_VERSION}"
# target: (release asset suffix, sha256)
NCNN = {
    "linux-x86_64": ("ubuntu-2604", "c4d6646e0416f4dc05358910315eb1e9f5c0727e0ab397a72dce6a203dfaa19e"),
    "android-arm64": ("android-vulkan", "6e0c5f9b397faf32b923de2ef6210af9bf375851869dceff06a8005331981086"),
}


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def download(url, name, expected):
    path = CACHE / name
    if not path.exists():
        CACHE.mkdir(parents=True, exist_ok=True)
        print(f"downloading {name}")
        partial = path.with_name(name + ".part")
        with urllib.request.urlopen(url, timeout=120) as response, open(partial, "wb") as out:
            shutil.copyfileobj(response, out)
        partial.replace(path)
    actual = sha256(path)
    if actual != expected:
        raise SystemExit(f"{path}: checksum {actual}, expected {expected}. Delete it and retry.")
    return path


def copy_members(archive, prefix, dest):
    """Extract the zip members under `prefix` into `dest`."""
    found = False
    for info in archive.infolist():
        if info.is_dir() or not info.filename.startswith(prefix):
            continue
        relative = Path(info.filename[len(prefix):])
        if relative.is_absolute() or ".." in relative.parts:
            raise SystemExit(f"unsafe path in archive: {info.filename}")
        target = dest / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(archive.read(info))
        found = True
    if not found:
        raise SystemExit(f"nothing under {prefix} in {archive.filename}")


def fetch_ncnn(target):
    """Lay every platform out the same way: <target>/include/ncnn and <target>/lib."""
    asset, checksum = NCNN[target]
    name = f"ncnn-{NCNN_VERSION}-{asset}"
    dest = THIRD / "ncnn" / target
    stamp = dest / ".stamp"
    if stamp.exists() and stamp.read_text() == checksum:
        return
    path = download(f"{NCNN_URL}/{name}.zip", f"{name}.zip", checksum)
    shutil.rmtree(dest, ignore_errors=True)
    with zipfile.ZipFile(path) as archive:
        prefix = f"{name}/arm64-v8a/" if target == "android-arm64" else f"{name}/"
        copy_members(archive, f"{prefix}include/", dest / "include")
        copy_members(archive, f"{prefix}lib/", dest / "lib")
    stamp.write_text(checksum)
    print(f"ncnn ready: {dest.relative_to(ROOT)}")


def load_converter():
    spec = importlib.util.spec_from_file_location("convert_srvgg", ROOT / "scripts" / "convert_srvgg.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def fetch_models():
    """Produce third_party/models as described, and checksummed, by models/manifest.json."""
    manifest = json.loads((ROOT / "models" / "manifest.json").read_text())
    dest = THIRD / "models"
    files = manifest["files"]
    if all((dest / n).exists() and sha256(dest / n) == h for n, h in files.items()):
        return
    dest.mkdir(parents=True, exist_ok=True)

    bundle = manifest["upstream_bundle"]
    path = download(bundle["url"], bundle["url"].rsplit("/", 1)[1], bundle["sha256"])
    with zipfile.ZipFile(path) as archive:
        copy_members(archive, "models/", dest)

    converter = load_converter()
    for model in manifest["convert"]:
        weights = download(model["url"], model["url"].rsplit("/", 1)[1], model["sha256"])
        converter.convert(weights, str(dest / model["name"]), scale=4)

    for name, expected in files.items():
        actual = sha256(dest / name)
        if actual != expected:
            raise SystemExit(f"model {name}: checksum {actual}, expected {expected}")
    print(f"models ready: {dest.relative_to(ROOT)}")


def host_target():
    if (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        raise SystemExit("EyeRobot is built on x86-64 Linux (Ubuntu 26.04)")
    return "linux-x86_64"


def main():
    targets = sys.argv[1:] or [host_target()]
    unknown = [t for t in targets if t not in NCNN]
    if unknown:
        raise SystemExit(f"unknown target(s) {unknown}; choose from {sorted(NCNN)}")
    for target in targets:
        fetch_ncnn(target)
    fetch_models()


if __name__ == "__main__":
    main()
