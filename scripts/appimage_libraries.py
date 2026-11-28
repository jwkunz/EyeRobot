#!/usr/bin/env python3
"""List the system libraries packed into an AppImage, with their copyright
notices, taken from the Ubuntu packages they came from.

    appimage_libraries.py APPIMAGE OUTPUT
"""
import subprocess
import sys
import tempfile
from pathlib import Path


def run(*command, **options):
    return subprocess.run(command, capture_output=True, text=True, **options)


def main():
    appimage, output = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
    with tempfile.TemporaryDirectory() as work:
        run(str(appimage), "--appimage-extract", cwd=work, check=True)
        names = sorted({f.name for f in Path(work, "squashfs-root").rglob("*.so*")})
    packages, unknown = {}, []
    for name in names:
        # "package:arch: /usr/lib/.../name"
        found = run("dpkg-query", "--search", f"*/lib/*/{name}").stdout.splitlines()
        if found:
            package = found[0].split(":")[0]
            packages.setdefault(package, []).append(name)
        else:
            unknown.append(name)
    if not packages:
        raise SystemExit("no bundled library could be traced to a package")

    parts = [
        "Libraries packed into the EyeRobot AppImage",
        "",
        "These come unmodified from Ubuntu packages and are linked dynamically, so",
        "they can be replaced: run the AppImage with --appimage-extract. Their source",
        "code is available from the Ubuntu archive (apt source NAME=VERSION).",
        "",
    ]
    for package in sorted(packages):
        version = run("dpkg-query", "--show", "--showformat=${source:Package}=${source:Version}", package).stdout
        parts.append(f"{package} (source {version}): {', '.join(packages[package])}")
    if unknown:
        parts += ["", "Added by the packaging tool: " + ", ".join(unknown)]
    for package in sorted(packages):
        notice = Path("/usr/share/doc", package, "copyright")
        parts += ["", "=" * 78, package, "=" * 78, "",
                  notice.read_text(errors="replace").strip() if notice.exists() else "(no copyright file)"]
    # The full texts that the Ubuntu notices refer to.
    for name in ("LGPL-2", "LGPL-2.1", "LGPL-3", "GPL-2", "GPL-3", "Apache-2.0"):
        text = Path("/usr/share/common-licenses", name)
        if text.exists():
            parts += ["", "=" * 78, name, "=" * 78, "", text.read_text().strip()]
    output.write_text("\n".join(parts) + "\n")
    print(f"{output}: {len(packages)} packages, {len(names)} libraries, {len(unknown)} untraced")


if __name__ == "__main__":
    main()
