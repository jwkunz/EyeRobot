#!/usr/bin/env python3
"""Gather the licenses of everything the apps are built from into one file,
client/web/public/licenses.txt. The web build includes it, so both apps can show
it, and releases attach it. Runs automatically before `npm run build`.

    python3 -I scripts/third_party_licenses.py

Libraries packed into the AppImage by the packaging tool are listed separately;
see appimage_libraries.py.
"""
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "client" / "web" / "public" / "licenses.txt"
TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-linux-android"]
NAMES = re.compile(r"^(license|licence|copying|notice|unlicense|patents)([-._].*)?$", re.IGNORECASE)

# Components that are not Rust crates or npm packages.
OTHERS = [
    ("Real-ESRGAN and its model weights", "https://github.com/xinntao/Real-ESRGAN", "licenses/Real-ESRGAN.txt"),
    ("ncnn", "https://github.com/Tencent/ncnn", "licenses/ncnn.txt"),
    ("glslang (part of ncnn)", "https://github.com/KhronosGroup/glslang", "licenses/glslang.txt"),
    ("LLVM libc++ (Android app)", "https://github.com/llvm/llvm-project", "licenses/LLVM-libcxx.txt"),
    ("LLVM OpenMP runtime (Android app)", "https://github.com/llvm/llvm-project", "licenses/LLVM-openmp.txt"),
    ("Mozilla Public License 2.0 (some Rust libraries; their source is on crates.io)", "https://www.mozilla.org/MPL/2.0/", "licenses/MPL-2.0.txt"),
    ("Orbitron typeface", "https://github.com/theleagueof/orbitron", "client/web/node_modules/@fontsource/orbitron/LICENSE"),
    ("@tauri-apps/api (MIT)", "https://github.com/tauri-apps/tauri", "client/web/node_modules/@tauri-apps/api/LICENSE-MIT"),
]


def crates():
    """Every crate that ends up inside the apps or the command: normal
    dependencies of our packages, on either platform."""
    found = {}
    for target in TARGETS:
        output = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
            cwd=ROOT, check=True, capture_output=True, text=True).stdout
        data = json.loads(output)
        packages = {p["id"]: p for p in data["packages"]}
        nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        pending = list(data["workspace_members"])
        seen = set()
        while pending:
            current = pending.pop()
            if current in seen:
                continue
            seen.add(current)
            for dep in nodes[current]["deps"]:
                if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                    pending.append(dep["pkg"])
        for identifier in seen - set(data["workspace_members"]):
            found[identifier] = packages[identifier]
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def license_files(folder):
    # Some crates carry C sources, with their licenses, in a subfolder.
    for directory in (folder, folder / "vendor"):
        if directory.is_dir():
            yield from sorted(f for f in directory.iterdir() if f.is_file() and NAMES.match(f.name))


def main():
    texts = {}  # license text -> who it covers
    unlisted = []
    for package in crates():
        folder = Path(package["manifest_path"]).parent
        label = f'{package["name"]} {package["version"]}'
        files = list(license_files(folder))
        for file in files:
            text = file.read_text(errors="replace").strip()
            texts.setdefault(text, []).append(f"{label} ({file.name})")
        if not files:
            authors = ", ".join(package.get("authors") or []) or "authors not stated"
            unlisted.append(f'{label}: {package.get("license") or "see its repository"}; {authors}; '
                            f'{package.get("repository") or ""}')

    rule = "=" * 78
    parts = [
        "EyeRobot: open source licenses",
        "",
        "EyeRobot itself is released under the MIT License:",
        "",
        (ROOT / "LICENSE").read_text().strip(),
    ]
    for name, address, path in OTHERS:
        parts += ["", rule, name, address, rule, "", (ROOT / path).read_text(errors="replace").strip()]
    parts += ["", rule, "Rust libraries", rule]
    for text, users in sorted(texts.items(), key=lambda item: item[1][0]):
        parts += ["", "-" * 78, *users, "-" * 78, "", text]
    if unlisted:
        parts += ["", rule, "Rust libraries that ship no license file; their stated license applies",
                  "(texts of the common licenses appear above)", rule, "", *unlisted]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(parts) + "\n")
    print(f"{OUT.relative_to(ROOT)}: {OUT.stat().st_size // 1024} kB, {len(texts)} distinct crate license texts")


if __name__ == "__main__":
    main()
