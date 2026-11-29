# Architecture

**Status: built for pictures.** The engine, command and both apps exist. Video is
proposed. Requirement IDs refer to
[requirements.md](requirements.md).

## Overview

```
 ┌──────────────────────── EyeRobot app (Tauri 2) ─────────────────────────┐
 │  client/web   TypeScript UI in the system WebView                       │
 │       │ commands ▼                              ▲ progress events       │
 │  client/app   Tauri shell  ── Kotlin plugin (share, service, MediaStore)│
 └───────┼─────────────────────────────────────────────────────────────────┘
         ▼                            eyerobot (CLI)
   eyerobot-engine  ◀─────────────────────┘
   jobs · model catalog · device choice · tiling · image files
         ▼
   eyerobot-ncnn    safe Rust over a small C++ shim
         ▼
   ncnn  ──▶  Vulkan GPU  or  CPU
```

## Repository layout

After LANline's. Items marked * do not exist yet.

```
VERSION                 the one place the project version lives
Cargo.toml              Rust workspace: core/* and client/app
client/
  web/                    Vite + TypeScript UI; npm commands run here
  app/                    Tauri 2 shell for desktop and Android (gen/android)
core/
  ncnn/                   build script, C++ shim, safe bindings
  engine/                 everything between a decoded picture and a finished one
  cli/                    the eyerobot command
models/                 manifest of model files and checksums
scripts/                dependencies, models, test references, licenses, packaging, signing, versions
licenses/               third-party license texts that are not found in packages
spike/                  the feasibility spike, kept for reference
book/                   The EyeRobot Book (mdBook)
docs/                   developer reference; build_notes/ *
.github/workflows/      ci.yml, pages.yml
```

## Why native, and only two platforms

A web version was considered and rejected: performance matters, and phone video
must keep running in the background. The desktop target is Ubuntu 26.04 alone,
as an AppImage. An AppImage needs at least the system libraries of the machine
that built it, so it is built on 26.04.

## Dependencies

`scripts/fetch_deps.py` takes ncnn from its prebuilt releases, pinned by version
and checksum, and lays every platform out the same way in `third_party/`. It
fetches and converts the models, checked against `models/manifest.json`. They
are compiled into the program (C-4) and are not committed to git. Building needs
the network; running never does (C-3).

Android needs **NDK r30**: the prebuilt ncnn was made with it, and r29 fails to
link.

## Engine

For each image:

1. Decode; read orientation, EXIF and ICC profile (IO-1, IO-4, IO-5). Drop
   location data here, so that no output path can carry it (IO-10).
2. Pick model, device and tile size (E-2, E-3). For a denoise strength `s`
   (M-6), load weights blended as `s × general + (1 − s) × wdn`.
3. For each tile: take it with 10 pixels of context, **mirrored** at image
   borders; run it; keep the centre.
4. Resample if the requested scale is not native (IO-3).
5. Write finished rows to the encoder as each row of tiles completes (E-5).
   PNG and JPEG allow this. WebP needs the whole image, so very large WebP
   output may have to be refused (IO-8).
6. Write to a temporary file, then rename, so a cancelled job leaves nothing
   half-written.

Transparency is split off, upscaled separately and recombined (IO-6).

One job runs at a time. Cancellation is checked between tiles (E-7).

**Threading rule:** every call into ncnn runs on one permanent thread, which
`core/ncnn` enforces. On Android a second thread crashes or hangs it (see
[the finding](feasibility.md#crash-found-and-fixed)).

### Device choice

With the setting on Auto (E-2), the first use of a model times one tile on
each device and caches the winner (E-8). The CPU uses one thread per physical
(on phones, fast) core. Before a GPU run, write a marker file and remove it on
success; a leftover marker at start-up means the driver crashed (E-4).

## User interface

A 192-megapixel result cannot be loaded into a WebView. The comparison view
(F-1) asks the engine for downscaled overviews and full-resolution crops of what
is on screen.

Plain TypeScript, as in LANline.

## Android specifics

Tauri covers the window and commands. The rest is Kotlin, in `MediaPlugin` and
`JobService`:

- receiving and sending shared pictures (F-4). Only other apps' `content://`
  addresses are accepted, and only the cache's `share` folder is offered out;
- decoding HEIC with the system decoder into a PNG; the engine reads the camera
  details from the HEIC file itself and carries them over (IO-9);
- a foreground service with a wake lock around long work (F-7, V-1);
- looking up file names, and replacing originals through MediaStore.

Everything that hands the app pictures (a drop, "Open with", a share) goes into
one waiting list, which the user interface opens at once if nothing would be
lost, and otherwise asks about.

Android 15 limits some foreground service types, including media processing, to
about six hours a day. Resumable jobs (V-2) must expect to be stopped. Verify the
current rules when designing video.

Release signing (PL-4) reads a properties file outside the repository. CI
recreates it from two GitHub secrets.

## Risks

| Risk | Plan |
|------|------|
| CI cannot catch Android-only faults, such as the threading one | Run the engine tests on a phone before each release |
| Android GPU drivers vary and can crash | CPU fallback and crash marker |
| An AppImage carries its own web view, which can clash with the system's graphics libraries | Test the packaged file, not only the build |
| The screen turning off moves the app to slow cores | Foreground service (M3); test it |
| Very slow models on weak devices | Fast default, preview, time estimates |
