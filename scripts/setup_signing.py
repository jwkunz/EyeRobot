#!/usr/bin/env python3
"""Set up Android release signing, without any typing or copying of keys.

    python3 -I scripts/setup_signing.py                      create the key (once)
    python3 -I scripts/setup_signing.py --github OWNER/REPO  also give it to GitHub

The key, its password and a backup are kept outside the repository. Running this
again never replaces an existing key: apps signed with a new key could not
update ones signed with the old one.

Needs `keytool` (part of any JDK), and for --github the signed-in `gh` tool.
"""
import argparse
import base64
import os
import secrets
import subprocess
import zipfile
from pathlib import Path

DIR = Path.home() / ".config" / "eyerobot" / "signing"
KEYSTORE = DIR / "eyerobot-release.p12"
PROPERTIES = DIR / "keystore.properties"
BACKUP = Path.home() / "eyerobot-signing-backup.zip"
ALIAS = "eyerobot"


def read_properties():
    pairs = (line.split("=", 1) for line in PROPERTIES.read_text().splitlines() if "=" in line)
    return dict(pairs)


def private_file(path, data):
    """Write a file only its owner can read, from the moment it exists."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "wb") as f:
        f.write(data)


def create():
    if KEYSTORE.exists() and PROPERTIES.exists():
        print(f"Using the existing key in {DIR}")
        return
    if KEYSTORE.exists() or PROPERTIES.exists():
        raise SystemExit(f"{DIR} is incomplete. Restore it from {BACKUP}; nothing was changed.")
    if BACKUP.exists():
        raise SystemExit(f"A backup exists at {BACKUP}. Unzip it into {DIR} instead of making a new key.")
    DIR.mkdir(parents=True, exist_ok=True)
    DIR.chmod(0o700)
    password = secrets.token_urlsafe(32)
    # The password goes through the environment, not the visible command line.
    subprocess.run(
        ["keytool", "-genkeypair", "-keystore", str(KEYSTORE), "-storetype", "PKCS12",
         "-alias", ALIAS, "-keyalg", "RSA", "-keysize", "4096", "-validity", "10000",
         "-dname", "CN=EyeRobot, O=Numerius Engineering LLC",
         "-storepass:env", "ER_PASS", "-keypass:env", "ER_PASS"],
        env={**os.environ, "ER_PASS": password}, check=True,
    )
    KEYSTORE.chmod(0o600)
    private_file(PROPERTIES, (
        f"storeFile={KEYSTORE.name}\nstorePassword={password}\n"
        f"keyAlias={ALIAS}\nkeyPassword={password}\n").encode())
    print(f"Created the signing key in {DIR}")


def backup():
    if BACKUP.exists():
        return
    private_file(BACKUP, b"")
    with zipfile.ZipFile(BACKUP, "w") as archive:
        for path in (KEYSTORE, PROPERTIES):
            archive.write(path, path.name)
    print(f"Saved a backup to {BACKUP}")
    print("Copy it somewhere safe, away from this computer. It contains the password.")


def upload(repo):
    values = {
        "ANDROID_KEYSTORE_BASE64": base64.b64encode(KEYSTORE.read_bytes()).decode(),
        "ANDROID_KEYSTORE_PASSWORD": read_properties()["storePassword"],
    }
    for name, value in values.items():
        # Sent on standard input, so it appears in no command line or log.
        subprocess.run(["gh", "secret", "set", name, "--repo", repo], input=value, text=True, check=True)
    print(f"GitHub repository {repo} can now sign releases.")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--github", metavar="OWNER/REPO", help="store the key in this repository's secrets")
    args = ap.parse_args()
    create()
    backup()
    if args.github:
        upload(args.github)


if __name__ == "__main__":
    main()
