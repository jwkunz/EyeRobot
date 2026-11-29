# Requirements

**Status: draft for review.** Written from the requirements interview of
2026-11-28, the first review of this document the same day, and the
[feasibility spike](feasibility.md).

**Src** says where a requirement came from:

- **I**: decided in the interview or the review.
- **P**: proposed while writing this up. Not yet agreed.

## Product

EyeRobot enhances (super-resolves) images and, later, videos with
[Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN). It is a desktop app, an
Android app and a command-line tool. All processing happens on the device.

## Releases

| Version | Scope | Src |
|---------|-------|:---:|
| 1.0.0 | Pictures on desktop and Android: enhancing, editing, saving | I |
| 1.1.0 | Comparison slider (F-1) | I |
| 1.2.0 | Quick preview (F-3) | I |
| 1.3.0 | Batch queue (F-2) | I |
| 1.4.0 | Drag and drop (F-5) | I |
| 1.5.0 | "Open with" (F-5) | I |
| 1.6.0 | Sharing on Android (F-4) | I |
| 1.7.0 | Background jobs on Android (F-7) | I |
| 1.8.0 | HEIC on Android (IO-9) | I |
| Later | Video; the later editing tools (ED-6) | I (video number not set) |

1.1.0 to 1.7.0 were development steps, released together as 1.8.0.

## Platforms and distribution

| ID | Requirement | Src |
|----|-------------|:---:|
| PL-1 | Desktop: Ubuntu 26.04 on x86-64, distributed as an AppImage. No other desktop system | I |
| PL-2 | Android 11 (API 30) or newer, arm64 | I |
| PL-3 | Free and open source, downloaded from GitHub Releases | I |
| PL-4 | The Android download is a release-signed APK, so that new versions install over old ones. A script sets up the key, with no typing or copying of keys | I |
| PL-5 | Application ID `io.github.jwkunz.eyerobot` | I |
| PL-6 | MIT license, Copyright 2026 Numerius Engineering LLC, with third-party notices | I |

The signing key lives outside the repository, with a backup (see
`scripts/setup_signing.py`). If both copies are lost, users must uninstall
before they can install a newer version.

## Constraints

| ID | Requirement | Src |
|----|-------------|:---:|
| C-1 | Tauri 2: one TypeScript UI and one Rust core for desktop and Android | I |
| C-2 | Inference through ncnn, using Vulkan where it helps | I |
| C-3 | No network access: no telemetry, update check or model download. The Android app does not request the `INTERNET` permission | I |
| C-4 | All models ship inside the app | I |
| C-5 | Repository layout, documentation, versioning and CI follow LANline | I |

## Models

| ID | Model | Use | Native scale | Weights |
|----|-------|-----|:------------:|--------:|
| M-1 | `realesrgan-x4plus` | Photos, best quality, slowest | 4 | 32 MB |
| M-2 | `realesr-general-x4v3` (with `-wdn-`) | Photos and real footage, fast | 4 | 2 × 4.7 MB |
| M-3 | `realesrgan-x4plus-anime` | Drawings and art | 4 | 8.6 MB |
| M-4 | `realesr-animevideov3` | Animation, fastest | 2, 3, 4 | 3 × 1.2 MB |

All four are decided (**I**). User-imported models and face enhancement (GFPGAN)
are out of scope.

| ID | Requirement | Src |
|----|-------------|:---:|
| M-5 | `realesr-general-x4v3` is the default model | I |
| M-6 | A denoise strength slider, shown only for `realesr-general-x4v3`, from 0 (keep noise) to 1 (strongest). It blends the two weight files as upstream does | I |
| M-7 | The slider starts at 0.5, as upstream does | P |

## Image features (0.1)

### Input and output

| ID | Requirement | Src |
|----|-------------|:---:|
| IO-1 | Read PNG, JPEG and WebP | P |
| IO-9 | Android: also read HEIC, using the phone's built-in decoder. Results are JPEG, in sRGB | I (output: P) |
| IO-2 | Write PNG, JPEG or WebP, with a quality setting for lossy formats | I |
| IO-3 | Scale 2×, 3× or 4×. Models without that native scale run at 4× and are resampled down with a Lanczos filter, as upstream does | I (method: P) |
| IO-4 | Keep EXIF data, except location (IO-10), and apply EXIF orientation, without rotating twice | I |
| IO-10 | Always remove location data from results, wherever it is stored (EXIF, XMP). Originals are not changed | I |
| IO-5 | Keep the ICC color profile | P |
| IO-6 | Keep transparency | P |
| IO-7 | Never overwrite the original unless the user chooses "Replace original" and confirms. Check that it still holds the chosen picture, and write nothing otherwise | I (check: P) |
| IO-8 | Say before starting when a size exceeds the chosen format's limit (WebP: 16383 pixels per side) and offer PNG | P |

### Features

| ID | Requirement | Src |
|----|-------------|:---:|
| F-1 | Before/after comparison with a slider, zoom and pan | I |
| F-2 | Batch queue: many images or a folder, processed in turn, with progress, cancel, and one failure not stopping the rest | I (detail: P) |
| F-3 | Quick preview: enhance a chosen crop to compare models before a full run | I |
| F-4 | Android: receive images from other apps' Share menu, and share results | I |
| F-5 | Desktop: "Open with" and drag and drop. An AppImage appears under "Open with" only once it is integrated into the desktop | I (drag and drop: P) |
| F-6 | Show an estimated time before a run and remaining time during it | P |
| F-7 | Android: image batches continue in the background with a notification | P |
| F-8 | Android: save results to `Pictures/EyeRobot` without broad storage permission | P |
| F-9 | Save a copy in one step; saving is never automatic | I (not automatic: P) |
| F-10 | Tap a picture to see it full screen, with zoom and pan | I |
| F-11 | "Repeat" enhances the latest result again; "Decimate" halves its width and height. They can be combined freely | I (halving: P) |
| F-12 | Steps are kept losslessly; conversion to the original's format happens only when saving | P |
| F-13 | Show the net scale after repeated steps, with the result's size and the steps taken. Cropping does not change the net scale | I (crop rule: P) |
| F-14 | No step may make more than 300 megapixels, and Decimate works at any size | I (limit: P) |
| ED-1 | The same adjustment tools before enhancing and after it, with a live preview that does not alter files until saved | I |
| ED-2 | Rotate, mirror, flip, crop; exposure, contrast, saturation, warmth; sharpen and noise reduction | I |
| ED-3 | Common filters, with adjustable strength: black and white, noir, sepia, vintage, vivid, fade, warm, cool, vignette | I (selection: P) |
| ED-4 | Edits to a result are included when saving; "Apply" makes them part of it, so that Repeat and Decimate include them | I |
| ED-5 | Press and hold a picture to compare it without the edits | I |
| ED-6 | Later: highlights, shadows, tint, blur, straighten and auto levels | I (later) |
| UI-1 | A futuristic, space-like theme | I |

### Processing

| ID | Requirement | Src |
|----|-------------|:---:|
| E-1 | Fall back to the CPU when there is no usable Vulkan GPU, with a warning and time estimate | I |
| E-2 | A device setting of Auto, GPU or CPU. Auto is the default | I |
| E-8 | Auto chooses by measured speed, not by assuming the GPU wins | P |
| E-9 | On a Samsung Galaxy S21, the default model enhances a 12-megapixel photo in 3 minutes or less | I |
| E-3 | Choose tile size automatically from available memory; retry smaller after a GPU memory failure | P |
| E-4 | If a GPU driver crashes the app, use the CPU for that device on the next start | P |
| E-5 | A 12-megapixel photo at 4× completes on a mid-range phone without running out of memory | P |
| E-6 | Output matches upstream `realesrgan-ncnn-vulkan` on reference images: 50 dB PSNR or better on desktop, 40 dB on phones, which trade precision for speed | P |
| E-7 | Cancel takes effect within one tile | P |

### Command line

| ID | Requirement | Src |
|----|-------------|:---:|
| CLI-1 | An `eyerobot` command on desktop, built on the same engine as the app | I |
| CLI-3 | The command is part of the AppImage and runs when given arguments | P |
| CLI-2 | Single files and folders; model, scale, denoise, format, quality, device and tile size; list devices and models | P |

## Video features (later release)

To be detailed in a second interview first.

| ID | Requirement | Src |
|----|-------------|:---:|
| V-1 | Long jobs continue in the background (Android: foreground notification) | I |
| V-2 | Jobs resume after a crash or restart without redoing finished work | I |
| V-3 | Desktop reads and writes video with a bundled LGPL build of FFmpeg | I |
| V-4 | Android uses the built-in MediaCodec | I |
| V-5 | Keep frame rate, duration and audio | P |

## Quality and documentation

| ID | Requirement | Src |
|----|-------------|:---:|
| Q-1 | CI builds the AppImage, the stand-alone command, the APK and the book and runs the tests on the CPU; a `v*` tag on `main` publishes the book and the release | I |
| Q-2 | Releases state what was tested on real hardware. Today that is an Ubuntu 26.04 laptop (Intel HD 620) and a Samsung Galaxy S21 | P |
| D-1 | Short README, developer docs, build notes per version | I (as LANline) |
| D-2 | The EyeRobot Book on GitHub Pages, in two parts: Theory (what Real-ESRGAN does, for undergraduate computer science students) and Practice (installing and using the app, command reference, troubleshooting) | I |

## Out of scope

LAN or cloud processing, app stores, a web version, Windows, macOS, iOS, other
Linux distributions and Ubuntu releases before 26.04, 32-bit Android,
user-imported models, face enhancement, training models, HEIC on desktop.

## Open questions

1. **Video encoding (V-3).** An LGPL FFmpeg cannot include x264. H.264 output
   would depend on hardware encoders or OpenH264; VP9 and AV1 are alternatives.
   Decide before the video work.
