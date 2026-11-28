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

**Status: working prototype (0.0.1).** Pictures only; video is planned.

- Enhance PNG, JPEG and WebP pictures 2×, 3× or 4× with four Real-ESRGAN models.
- Repeat or decimate (halve) the result, keeping every step lossless.
- Adjust before and after: crop, rotate, light and color, filters, sharpening and
  noise reduction.
- Zoom, compare, save a copy or replace the original. Location data is removed.

The desktop AppImage also works as a command:

```bash
./eyerobot-0.0.1-x86_64.AppImage enhance photo.jpg      # see --help
```

## Get it

| Where | What |
|-------|------|
| [Install on Ubuntu](https://jwkunz.github.io/EyeRobot/practice/install-ubuntu.html) | Ubuntu 26.04, x86-64: one AppImage file |
| [Install on Android](https://jwkunz.github.io/EyeRobot/practice/install-android.html) | arm64, Android 11 or newer recommended |
| [Latest builds](https://github.com/jwkunz/EyeRobot/actions/workflows/ci.yml?query=branch%3Amain+is%3Asuccess) | Open the newest successful run; downloads are under **Artifacts** (GitHub sign-in needed) |

There are no numbered releases yet.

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

## Versioning

```bash
node scripts/version.mjs                # print the version
node scripts/version.mjs set 0.1.0      # update VERSION, Cargo and npm files
node scripts/version.mjs check          # fail if they disagree
```

## Continuous integration

[`ci.yml`](.github/workflows/ci.yml) builds the AppImage and the Android APK, and
tests the models on the CPU. It has no GPU, so it cannot show that GPU
processing works.

## License

MIT. See [LICENSE](LICENSE). Copyright © 2026 Numerius Engineering LLC.
