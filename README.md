<p align="center">
  <img src="book/src/images/logo.png" alt="EyeRobot logo: a robotic eye" width="180">
</p>

<h1 align="center">EyeRobot</h1>

<p align="center">
  <a href="https://jwkunz.github.io/EyeRobot/"><strong>Read the book</strong></a> ·
  <a href="https://jwkunz.github.io/EyeRobot/practice/install-ubuntu.html">Install on Ubuntu</a> ·
  <a href="https://jwkunz.github.io/EyeRobot/practice/install-android.html">Install on Android</a>
</p>

Enhance pictures on your own device with
[Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN). A desktop app for Ubuntu
26.04, an Android app, and a command-line tool. Nothing is uploaded.

**Version 1.0** handles pictures; video is planned.

- Enhance PNG, JPEG and WebP pictures 2×, 3× or 4× with four Real-ESRGAN models.
- Repeat or decimate (halve) the result, keeping every step lossless.
- Adjust before and after: crop, rotate, light and color, filters, sharpening and
  noise reduction.
- Try the settings on one spot with a quick preview.
- Enhance several pictures, or a folder, in one go. Drag and drop them on the
  desktop.
- On Android, receive pictures from other apps' Share menu, share results, read
  HEIC, and keep working in the background.
- Zoom, compare before and after with a slider, save a copy or replace the
  original. Location data is removed.

The desktop AppImage also works as a command:

```bash
./eyerobot-v*-x86_64.AppImage enhance photo.jpg      # see --help
```

## Get it

Download from the **[latest release](https://github.com/jwkunz/EyeRobot/releases/latest)**.

| For | File | Guide |
|-----|------|-------|
| Android 11 or newer, arm64 | `eyerobot-v…-android-arm64.apk` | [Install on Android](https://jwkunz.github.io/EyeRobot/practice/install-android.html) |
| Ubuntu 26.04, x86-64 | `eyerobot-v…-x86_64.AppImage` | [Install on Ubuntu](https://jwkunz.github.io/EyeRobot/practice/install-ubuntu.html) |
| Command line only | `eyerobot-v…-linux-x86_64-cli.tar.gz` | [The command line](https://jwkunz.github.io/EyeRobot/practice/command-line.html) |

## Documentation

**[The EyeRobot Book](https://jwkunz.github.io/EyeRobot/)** has two parts:
*Theory*, on how Real-ESRGAN works, and *Practice*, on installing and using the
app. For developers:

| Document | What |
|----------|------|
| [Requirements](docs/requirements.md) | What EyeRobot will do, and open questions |
| [Architecture](docs/architecture.md) | How it is built |
| [Roadmap](docs/roadmap.md) | Order of work |
| [Feasibility](docs/feasibility.md) | Spike results: correctness and speed |
| [Legal](docs/legal.md) | Licenses and privacy |

## Repository layout

```
VERSION     the one place the project version lives
client/     web/ (TypeScript UI) and app/ (Tauri shell, desktop and Android)
core/       ncnn/ (inference), engine/ (files, editing, enhancing) and cli/
book/       The EyeRobot Book (mdBook), with its figure and measurement tools
models/     checksums of the model files
scripts/    dependencies, signing and versioning
docs/       developer reference
```

## Building

Build on Ubuntu 26.04 with Rust (stable), Node 22 or newer and Python 3. First
fetch ncnn and the models (needs the network, about 100 MB per platform):

```bash
python3 -I scripts/fetch_deps.py                  # this computer
python3 -I scripts/fetch_deps.py android-arm64    # the phone
cd client/web && npm ci
```

**Engine tests** need no GPU:

```bash
cargo test --release --workspace
cargo run --release -p eyerobot-engine --example bench    # time one model
```

**Desktop.** First install the system packages:

```bash
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev libssl-dev patchelf
```

Then:

```bash
(cd client/web && npm run tauri -- dev)      # run with live reload
scripts/build_appimage.sh                    # dist/eyerobot-VERSION-x86_64.AppImage
scripts/build_cli.sh                         # dist/…-cli.tar.gz, after a web build
```

`--self-test` runs the fast model on the CPU and GPU without opening a window.

**Android.** Needs JDK 17, the Android SDK, NDK r30 and the Rust target
`aarch64-linux-android`. Google's newer SDK command-line tool reports usage data
unless every command passes `--no-metrics`; the NDK can instead be
[downloaded directly](https://developer.android.com/ndk/downloads). Set `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME`, then in
`client/web/`:

```bash
npm run tauri -- android build --apk --target aarch64
```

The APK lands in `client/app/gen/android/app/build/outputs/apk/`. Without a
signing key it is unsigned and cannot be installed.

## The book

Needs [mdBook](https://rust-lang.github.io/mdBook/).

```bash
mdbook serve book --open
```

It is published to GitHub Pages when `book/` changes on `main`.

## Signing the Android app

```bash
python3 -I scripts/setup_signing.py                          # once
python3 -I scripts/setup_signing.py --github OWNER/REPO      # so CI can sign too
```

The key is stored in `~/.config/eyerobot/signing/`, with a backup in
`~/eyerobot-signing-backup.zip`. Keep a copy of the backup somewhere else, and
never commit it.

## Versioning and releasing

```bash
node scripts/version.mjs                # print the version
node scripts/version.mjs set 1.1.0      # update VERSION, Cargo and npm files
node scripts/version.mjs check          # fail if they disagree
```

To release: set the version, write `docs/build_notes/X.Y.Z.md` (it becomes the
release's description), update the book, commit and push to `main`, and wait for
the build to pass. Then tag that commit:

```bash
git tag -a vX.Y.Z -m "EyeRobot X.Y.Z" && git push origin vX.Y.Z
```

## Continuous integration

[`ci.yml`](.github/workflows/ci.yml) builds the AppImage, the stand-alone
command, the Android APK and the book, runs the tests on the CPU, and assembles
the release files. It has no GPU, so it cannot show that GPU processing works.

On a `v*` tag it also publishes the book and a GitHub release. It refuses if the
tag does not match `VERSION`, the commit is not on `main`, or the APK is not
signed with the project's key. [`pages.yml`](.github/workflows/pages.yml)
republishes the book when `book/` changes between releases.

## License

MIT. See [LICENSE](LICENSE). Copyright © 2026 Numerius Engineering LLC.
