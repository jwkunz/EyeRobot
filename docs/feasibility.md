# Feasibility spike results

Run on 2026-11-28 with the code in [`../spike/`](../spike/).

## Verdict

**Rust can drive Real-ESRGAN through ncnn, and the output matches upstream.**
The design is viable on desktop Linux. Speed on weak hardware is the main
product constraint. Android, Windows and macOS have **not** been tried.

## What was built

A Rust program that tiles an image and calls a C++ shim of about 60 lines over
ncnn 20261020 (prebuilt, statically linked). The release binary is 25 MB without
models.

## Correctness

Compared with the official `realesrgan-ncnn-vulkan` (20220424) on the same GPU,
220 × 220 input, tile 128:

| Model | PSNR against upstream | Largest difference (of 255) |
|-------|----------------------:|----------------------------:|
| `realesr-animevideov3` ×4 | 58.4 dB | 3 |
| `realesrgan-x4plus-anime` | 56.4 dB | 11 |
| `realesrgan-x4plus` | 56.4 dB | 6 |

The first attempt differed by up to 189 levels along the image border. Upstream
**mirrors** pixels beyond the edge when padding; the spike repeated them. The
engine must mirror.

## Converted models

Upstream publishes `realesr-general-x4v3` and `-wdn-x4v3` only as PyTorch files.
[`convert_srvgg.py`](../scripts/convert_srvgg.py) converts them using only the Python standard library.

- Both load and produce plausible images (checked by eye).
- GPU and CPU results agree (58 to 60 dB, largest difference 5).
- **Not compared against PyTorch.** Do this before release.
- Denoise blending (upstream: `s × general + (1 − s) × wdn`) is not implemented.

## Speed

Intel Core i7-7600U (2 cores, 4 threads) with HD Graphics 620, Mesa 26.0.8.
256 × 256 input, 4×, tile 128, CPU with 2 threads. Model loading excluded.

| Model | CPU | GPU | CPU, 12 MP photo | GPU, 12 MP photo |
|-------|----:|----:|-----------------:|-----------------:|
| `realesr-animevideov3` | 1.0 s | 1.9 s | 3 min | 6 min |
| `realesr-general-x4v3` | 1.9 s | 3.5 s | 6 min | 11 min |
| `realesrgan-x4plus-anime` | 10 s | 18 s | 31 min | 55 min |
| `realesrgan-x4plus` | 40 s | 71 s | 2 h | 3.6 h |

The 12 MP columns are **extrapolated** from the small input and ignore thermal
throttling.

The machine was shared with other work during testing, with load averages from 3
to 9. Treat figures as roughly ±30%, and the CPU-over-GPU result as specific to
this hardware.

## Findings that shape the design

1. **The GPU is not always faster.** Here the CPU won by about 1.7 to 2 times.
   Device choice should be measured.
2. **More CPU threads than cores can hurt.** Under load, 4 threads ranged from
   2.2 to 4.9 s where 2 threads held at 2.2 s. Default to physical cores.
3. **First model load can be slow.** GPU loads took 0.3 to 35 s; the long ones
   were early runs. Probably shader compilation, not isolated. Use a pipeline
   cache and show a "preparing" state.
4. **CPU memory is large for the big models:** peak 1.7 GB for `x4plus` and
   1.5 GB for `x4plus-anime` at tile 128, against about 80 MB for compact
   models. Phones need smaller tiles on the CPU. GPU runs showed about 105 MB of
   process memory, which may exclude driver allocations.
5. **Output size matters.** A 12 MP input at 4× is 192 MP, 576 MB uncompressed.
   Write it out in strips.
6. **Video is slow on this class of hardware.** With the fastest model, one
   minute of 720p at 30 fps extrapolates to about 7 hours on this CPU.

## Not covered

Android (the NDK is not installed), Windows, macOS and MoltenVK, Tauri
integration, discrete GPUs, images with transparency, EXIF, and large images.

## Platform proof (M0)

The spike's open items, as of milestone M0 on 2026-11-28.

| Check | Result |
|-------|--------|
| AppImage on Ubuntu 26.04 (build laptop) | Runs on CPU and GPU, in its window and with `--self-test`; no `libfuse2` needed. 143 MB |
| AppImage on a clean Ubuntu 26.04 | **Not tried** |
| APK build | Built, release-signed with the project key, arm64. 69 MB |
| APK network permission (C-3) | None requested |
| APK on the Galaxy S21 | **Not tried yet**, so it is also unknown whether the app works without the network permission |
| Phone speeds | **Pending** |
| Continuous integration | **Never run**: there is no GitHub repository yet |

Build facts worth keeping:

- Android needs NDK r30 for the prebuilt ncnn; r29 fails to link.
- Ubuntu 26.04 libraries defeat the `strip` inside the AppImage tool, so the
  build sets `NO_STRIP=true`.
- The AppImage build downloads Tauri's packaging tools, which are not pinned by
  checksum here.

In the app on the laptop, one run each: `realesr-animevideov3` ×4 took 0.8 s on
the CPU and 2.1 s on the GPU; `realesr-general-x4v3` 1.4 s and 4.2 s. The GPU
pictures matched the CPU's at 60 dB or better.
