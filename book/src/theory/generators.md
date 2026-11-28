# Inside the generators

The network that makes pictures is called the **generator**. EyeRobot ships four
choices built on two designs.

![Block diagrams of SRVGGNetCompact and RRDBNet](../images/generators.svg)

## Where to do the work

An early approach was to enlarge the input with bicubic interpolation first, then
let a network sharpen it. At 4× that makes every layer process sixteen times as
many pixels. Both designs here do the opposite: **compute at the small size and
enlarge at the end**.

### Pixel shuffle

How do you turn small feature maps into a large picture? Pixel shuffle (also
called sub-pixel convolution) produces r² output channels per color at the small
size, then rearranges them into an r × r block:

```text
out[r·y + i][r·x + j][c] = in[y][x][c·r² + r·i + j]        0 ≤ i, j < r
```

No arithmetic is involved, only moving values. For r = 4 and three colors, the
last convolution must therefore produce 48 channels.

## The compact network: SRVGGNetCompact

The design behind *Fast general* and *Anime video* is a plain chain:

```text
f = PReLU(conv(x))                      3 → 64 channels
repeat N times:  f = PReLU(conv(f))     64 → 64
r = conv(f)                             64 → 48
y = pixel_shuffle(r, 4) + nearest_upsample(x, 4)
```

N is 32 for the general model and 16 for the anime video model.

The last line is the important one. A copy of the input, enlarged by simply
repeating pixels, is added to the output. The network never has to reproduce the
picture's colors and large shapes; it learns only the **difference** between the
blocky copy and a good result. That is an easier function to learn, and it is why
so small a network works at all.

## The large network: RRDBNet

*Best quality photo* and *Anime and art* use the generator introduced by ESRGAN,
which Real-ESRGAN adopts unchanged for 4×. Its building block is the
**Residual-in-Residual Dense Block (RRDB)**.

![A dense block with five convolutions, and three dense blocks inside an outer residual connection](../images/rrdb.svg)

- **Dense connections.** Convolution k receives the block's input *concatenated*
  with the outputs of all earlier convolutions. The input has 64 channels and
  each of the first four layers adds 32, so the fifth reads 64 + 4·32 = 192
  channels and returns 64. Early features stay directly available to later
  layers.
- **Residual scaling.** The block's output is multiplied by β = 0.2 before being
  added back. In a network hundreds of layers deep, full-strength additions can
  make training unstable.
- **Nesting.** Three dense blocks form one RRDB, with a further residual around
  them.
- **No batch normalization.** ESRGAN removed it: statistics gathered from
  training batches can mismatch a new picture and cause artifacts, especially in
  deep networks trained adversarially. Removing it also saves memory and time.

After the trunk of 23 blocks (6 for the anime model), the features are enlarged
by 2× nearest-neighbor interpolation followed by a convolution, twice. (This
network does *not* use pixel shuffle.)

> Real-ESRGAN also trains 2× and 1× versions of this network by running
> *pixel-unshuffle* first, which trades picture size for channels. EyeRobot does
> not use them: for 2× and 3× it runs a 4× model and resamples.

## The numbers

Measured from the model files EyeRobot ships
([`model_stats.py`](https://github.com/jwkunz/EyeRobot/blob/main/book/tools/model_stats.py)):

| Model | Convolutions | Weights | Work per input pixel | 12-megapixel photo | Receptive field |
|-------|-------------:|--------:|---------------------:|-------------------:|----------------:|
| Anime video | 18 | 0.62 M | 0.62 M MACs | 7.4 × 10¹² | 37 px |
| Fast general | 34 | 1.21 M | 1.21 M MACs | 14.5 × 10¹² | 69 px |
| Anime and art | 96 | 4.47 M | 5.7 M MACs | 68 × 10¹² | 188 px |
| Best quality photo | 351 | 16.70 M | 17.9 M MACs | 215 × 10¹² | 698 px |

- For the compact networks, **work per pixel is almost equal to the number of
  weights**: every weight is used once for each input pixel, because everything
  runs at the input size. For RRDBNet it is larger, because its last layers run
  at 2× and 4×, where each weight is used 4 or 16 times.
- The largest model does about **fifteen times** the work of Fast general. Whether
  its output is fifteen times better is a fair question; look at the pictures.
- The receptive field is a theoretical limit. In practice nearby pixels dominate
  by a wide margin, which matters when [cutting pictures into
  tiles](inference.md).

## Different networks, different taste

The same small, undamaged input, enlarged 4×:

![A drawn house enlarged by several methods; the photo model restores the bricks, the anime model flattens them into a few lines](../images/compare-clean-house.png)

The anime model, trained for drawings, flattens texture into smooth areas and
bold lines. The photo model restores a brick pattern. Neither saw the original.
Choosing a model is choosing a set of assumptions.
