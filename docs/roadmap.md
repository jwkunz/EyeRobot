# Roadmap

Riskiest work first. Each milestone ends with something that can be checked.

| Milestone | Scope | Done when | Status |
|-----------|-------|-----------|:------:|
| Spike | Real-ESRGAN from Rust on Linux | [Results](feasibility.md) | ✅ |
| **M0** Platform proof | Repository layout, `VERSION`, CI skeleton; empty Tauri app that runs the models on Ubuntu and the Galaxy S21; install the NDK | Phone speeds recorded; no `INTERNET` permission; CI builds the AppImage and APK | [✅](feasibility.md#platform-proof-m0) |
| **M1** Engine and CLI | `core/`: models, denoise blending, tiling, device choice, formats, metadata, transparency, strips | CLI meets E-6; converted models checked against PyTorch | ✅ |
| **M2** Desktop app | Queue, preview, comparison view, drag and drop, "Open with" | Image requirements pass on Linux | ✅ (1.8.0) |
| **M3** Android app | Share in and out, background batches, MediaStore | Image requirements pass on the phone, including E-5 | Built (1.8.0); phone checks in the [build notes](build_notes/1.8.0.md) |
| **M4** Release 1.0.0 | Packaging, release workflow, book, legal notices, build notes | `v1.0.0` published | ✅ |
| **M5** Video | Second interview, then desktop FFmpeg, Android MediaCodec, resumable jobs | A release with video | |

See also the [open questions](requirements.md#open-questions).
