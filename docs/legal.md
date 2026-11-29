# Legal

**This is not legal advice.**

## License

EyeRobot is released under the MIT License. See [`../LICENSE`](../LICENSE).

> Copyright © 2026 Numerius Engineering LLC.

## Third-party components

The license texts of what ships are gathered by `scripts/third_party_licenses.py`
into a file that both apps can show and each release attaches. The libraries packed
into the AppImage are listed, with their Ubuntu copyright notices, by
`scripts/appimage_libraries.py`. The main components:

| Component | Role | License |
|-----------|------|---------|
| [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN) and its model weights | Models | BSD-3-Clause, © 2021 Xintao Wang |
| [Real-ESRGAN-ncnn-vulkan](https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan) | Reference for tiling and padding | MIT |
| [ncnn](https://github.com/Tencent/ncnn) | Inference | BSD-3-Clause, with third-party parts listed in its license |
| glslang | Shader compiler used by ncnn | Several permissive licenses |
| WebKitGTK and GTK, packed into the AppImage | Desktop window and web view | Mainly LGPL |
| [Orbitron](https://github.com/theleagueof/orbitron) typeface, bundled | Headings | SIL Open Font License 1.1 |
| Tauri and Rust crates | App framework | Mostly MIT / Apache-2.0 |
| FFmpeg (planned, for video) | Desktop video | LGPL-2.1-or-later when built without GPL parts |

To check before release:

- The weights come from a BSD-3-Clause repository. Some data used to train
  super-resolution models carries research-only terms; decide whether that
  matters for your use.
- Video codecs can carry patent obligations separate from software licenses.

HEIC pictures are decoded by Android itself; EyeRobot ships no HEIC decoder.

## Privacy

The app makes no network connections and collects nothing. Images stay on the
device. Results keep the original's EXIF data, such as camera and date, but
location data is always removed. Originals are not changed.
