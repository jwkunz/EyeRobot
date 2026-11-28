# Feasibility spike

Throwaway code that answers one question: can Rust drive Real-ESRGAN through
ncnn, and how fast is it? Results are in
[`../docs/feasibility.md`](../docs/feasibility.md). Linux only.

Needs Rust, a C++ compiler, `curl`, `unzip` and Python 3. The prebuilt ncnn is
the Ubuntu 26.04 build; set `NCNN_DIR` to use another.

```bash
chmod +x spike/fetch.sh
spike/fetch.sh                      # downloads about 130 MB into third_party/
cd spike && cargo build --release

./target/release/eyerobot-spike --list-gpus
./target/release/eyerobot-spike \
    ../third_party/converted/realesr-general-x4v3 4 -1 128 2 \
    ../third_party/realesrgan-bin/input2.jpg out.png
```

Arguments: model path without extension, scale, GPU index (`-1` for CPU), tile
size, CPU threads, input, output.
