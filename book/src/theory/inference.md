# From network to app

Training happens once, on large GPUs. This chapter is about running the finished
network on a laptop or a phone.

## The pipeline

```text
decode → edit → tiles → network → resample → encode
```

EyeRobot's networks run in [ncnn](https://github.com/Tencent/ncnn), a compact
inference library with CPU and Vulkan (GPU) back ends. The application is written
in Rust, and the same engine serves the desktop app, the Android app and the
command line.

## Converting a model

A trained network is a graph plus numbers. Moving it to another library means
translating both. Two checks guard against silent mistakes: EyeRobot's pictures
are compared with those of the authors' own program (about 56 dB PSNR on a
desktop), and the two converted compact models with the original PyTorch
implementation (about 90 dB, essentially identical).

## Memory: tiles

A 12-megapixel photo enlarged 4× is 192 megapixels, or **576 MB** of raw pixels,
and the network's intermediate feature maps (64 or more channels) would need far
more. So the picture is cut into squares, 128 pixels by default.

![Tiling with a border of context around each tile, and mirrored pixels at the picture's edge](../images/tiling.svg)

A pixel near a tile's edge needs neighbors from the next tile. Each tile is
therefore given **10 extra pixels** on every side, and the matching border of the
output is thrown away. At the picture's own edges the missing neighbors are
made by mirroring.

Ten pixels is far less than the [receptive field](generators.md). It works because
distant pixels have very little influence in practice, but it is an
approximation: tiled and untiled results are close, not identical. Getting the
mirroring wrong was visible too: repeating edge pixels, instead of mirroring them
as the authors' program does, changed border pixels by up to 189 levels out of 255.

Results are written to the file one strip of tiles at a time.

## Precision: speed against exactness

Weights and intermediate values can be stored as 32-bit or 16-bit floating-point
numbers. Half precision halves memory traffic and runs much faster on phone
processors. On a Galaxy S21, measured with EyeRobot:

| Arithmetic | Agreement with the reference | Time for a small test picture |
|------------|-----------------------------:|------------------------------:|
| Half precision | 43–47 dB | 0.45 s |
| Full precision | 56–89 dB | 1.13 s |

At half precision a typical pixel differs from the reference by about 1 level in
255. EyeRobot takes the speed.

## CPU or GPU?

It is tempting to assume the GPU wins. It depends on the hardware and on the
model:

- On a laptop with integrated Intel graphics, the **CPU was almost twice as
  fast** as the GPU for every model.
- On the Galaxy S21, the **CPU won for the small models and the GPU for the large
  ones**.

Large convolutions keep a GPU's many cores busy; small layers spend a larger
share of time moving data to and from it. EyeRobot's automatic setting times one
tile on each and remembers the faster.

Threads need care too. On the phone, eight CPU threads were about 2.5 times
*slower* than four: phones mix fast and slow cores, and work split evenly across
both waits for the slow ones.

## Other scales

The large and general models produce 4× only. For 2× or 3×, EyeRobot runs them at
4× and shrinks the result. The anime video model has native 2× and 3× versions.

## Shrinking properly

Keeping every second pixel is not a good way to halve a picture: detail finer
than the new grid can represent turns into false patterns (**aliasing**). A
low-pass filter must come first. **Decimate** and the 2× and 3× outputs use a
Lanczos-3 filter, widened in proportion to the shrinking:

```text
sinc(t) = sin(πt) / (πt)
L(t)    = sinc(t) · sinc(t/3)    for |t| < 3,  else 0
```

## Repeating

**Repeat** feeds a result back into a network. Be aware of what that means: the
second pass treats invented detail as real, and its input no longer resembles the
damaged photographs the network was trained on. Repeating can clean up a picture,
or drift towards a painted look. Alternating with Decimate gives the network
something closer to a small, sharp input. Intermediate results are kept lossless,
so what you see is the network's doing and not accumulated JPEG damage.
