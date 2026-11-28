# The super-resolution problem

**Super-resolution** takes a small picture and produces a larger one with more
visible detail. At 4× scale, every input pixel becomes a 4 × 4 block: sixteen
pixels, of which fifteen have to come from somewhere.

## Why there is no single right answer

Write the sharp picture as **y** and the small one as **x**. Making a small
picture is a function, **x = D(y)**, where D (the *degradation*) blurs, shrinks,
adds noise and compresses. Super-resolution asks for the inverse, and D has no
inverse: it throws information away, so many different sharp pictures lead to the
same small one.

A quick count shows the scale of it. A 4 × 4 block of 8-bit gray pixels can take
256¹⁶ values. The single pixel it shrinks to can take 256. On average,
256¹⁵ different blocks share each outcome.

Such a problem is called **ill-posed**. Every method must choose one answer among
the candidates, and the choice comes from assumptions about what pictures look
like. The methods differ in where those assumptions come from.

## Interpolation: assume pictures are smooth

Classical resizing estimates each new pixel from its neighbors.

- **Nearest neighbor** copies the closest input pixel. Fast, and blocky.
- **Bilinear** takes a weighted average of the 2 × 2 closest pixels.
- **Bicubic** fits cubic curves through 4 × 4 pixels. It is the usual default:
  smoother, with somewhat crisper edges.
- **Lanczos** uses a windowed *sinc* function over a wider neighborhood.

None of them can produce detail finer than the input's pixel grid allows. In
signal-processing terms, an image sampled at some spacing carries no frequencies
above half the sampling rate (the Nyquist limit), and interpolation does not
create new ones. Enlarged photos look soft for that reason.

## Learning: assume pictures look like other pictures

A learned method is shown many pairs *(x, y)* and fits a function G, with
millions of adjustable numbers θ, so that G(x) is close to y. What it "knows"
about edges, fur, bricks and lettering is stored in θ.

It can now add fine detail, because it has seen what fine detail usually goes
with a given blurry patch. The word *usually* matters.

> **The network does not recover lost information. It makes a plausible guess.**

Here is a scene drawn by a program, shrunk 4× and damaged, then enlarged by
several methods:

![Six crops of a sign: the pixelated input, a blurry bicubic enlargement, three neural results with sharp but garbled lettering, and the original](../images/compare-worn-sign.png)

The neural results are far sharper than bicubic. They also *invent letters*. The
large word is partly right; the small line has become confident nonsense. The
input did not contain enough information to read it, and the network filled the
gap with shapes that look like writing.

This is called **hallucination**, and it follows directly from the problem being
ill-posed. It is why an enhanced picture must never be treated as evidence of
what a number plate, a face or a document actually said.

## Measuring quality

If the original y is known, a result ŷ can be scored. The oldest score is the
**peak signal-to-noise ratio**:

```text
MSE  = (1/N) · Σ (yᵢ − ŷᵢ)²
PSNR = 10 · log₁₀ (255² / MSE)          in decibels, higher is better
```

PSNR is simple and widely reported, but it measures *distance per pixel*, not
whether a picture looks right. Measured on the scene above (one synthetic
picture, so treat the numbers as an illustration rather than a benchmark):

| Method | PSNR, clean input | PSNR, damaged input |
|--------|------------------:|--------------------:|
| Nearest neighbor | 22.47 dB | 20.94 dB |
| Bicubic | 23.39 dB | 21.18 dB |
| Fast general | 23.81 dB | 21.45 dB |
| Anime video | 23.79 dB | 23.19 dB |
| Anime and art | 21.82 dB | 22.06 dB |
| Best quality photo (x4plus) | 23.81 dB | 21.29 dB |

*Clean* means shrunk by bicubic resampling only. Most of the sharp, convincing
results score only a little above blurry bicubic, and one scores below it. A blurry answer is a
kind of average of all candidates, which keeps the pixel error low; a sharp answer
commits to one candidate, and is penalised for every stripe it places slightly
wrongly.

Researchers call this tension the **perception–distortion trade-off** (Blau and
Michaeli, 2018): beyond a point, making results look more natural makes them
less faithful pixel by pixel. Real-ESRGAN deliberately leans towards looking
natural. The [training chapter](losses.md) shows how.
