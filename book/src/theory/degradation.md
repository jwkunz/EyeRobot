# Training data: manufacturing damage

To train on pairs *(x, y)* you need both a bad picture and its good original.
Collecting such pairs with cameras is slow and covers few kinds of damage.
Real-ESRGAN's answer, and its main contribution, is to **train on synthetic data
only**: take good pictures and damage them by program. Its authors are Xintao
Wang, Liangbin Xie, Chao Dong and Ying Shan (2021).

The idea stands or falls on one question: *does the artificial damage resemble
real damage?* A network trained only on bicubic downsampling performs well on
bicubic downsampling and poorly on photographs, because real pictures are damaged
differently.

## The classical model

```text
x = D(y) = [ (y ⊛ k) ↓r + n ] JPEG
```

Read from the inside out: blur y with a kernel k, shrink by r, add noise n,
compress.

## High-order degradation

A picture from the internet has usually suffered more than once: taken on an old
phone, edited, resized, uploaded, recompressed, shared again. Real-ESRGAN
therefore applies the whole recipe repeatedly, with new random settings each time:

```text
x = (D₂ ∘ D₁)(y)           a "second-order" model
```

![A sign through each step: blur, shrink, noise, JPEG, and a second pass](../images/degradation.png)

(These steps use fixed settings chosen for illustration; training draws them at
random.)

### Blur

Camera shake, focus errors and resizing are modeled by convolution with a random
kernel, 7 to 21 pixels wide:

- **Gaussian**, round or elongated and rotated (probability 0.7);
- **generalized Gaussian**, with a shape parameter making it peakier or flatter
  (0.15);
- **plateau-shaped** kernels (0.15).

The standard deviation is drawn from 0.2–3 in the first pass and 0.2–1.5 in the
second. The second blur is skipped one time in five.

### Resize

Each pass resizes by *area*, *bilinear* or *bicubic* resampling, chosen at random,
and may shrink, enlarge or keep the size. (The final size is the target.)
Different methods leave different traces: some blur, some over-sharpen.

### Noise

- **Gaussian** noise, standard deviation 1–30 (1–25 in the second pass).
- **Poisson** noise, which models the random arrival of photons: its strength
  grows with brightness.

Each is applied with equal probability, and 40% of the time the same noise is
added to all three channels (gray noise) instead of independently (color noise).

### JPEG

Compression with a quality drawn from 30–95. JPEG cuts the picture into 8 × 8
blocks, transforms each with a discrete cosine transform and rounds the
coefficients coarsely, leaving block edges and speckle around outlines.

### Ringing and overshoot: the sinc filter

Over-sharpened and heavily compressed pictures show **ringing** (ghost lines
beside edges) and **overshoot** (halos). Both appear when high frequencies are cut
off abruptly. An ideal low-pass, or *sinc*, filter does exactly that:

![A sign low-pass filtered at two cut-off frequencies, showing ripples around the letters](../images/ringing.png)

Sinc filters are mixed in among the blur kernels and applied once more at the very
end (probability 0.8), in random order with the final JPEG step. Without them, the
paper reports, restored pictures *amplify* the ringing already present.

## Practicalities

Generating this damage on the fly is expensive, and processing a batch on a GPU
makes its examples too alike (all resized by the same factor, say). A **pool** of
180 recent examples is kept, and each training batch is drawn from it at random.

## What follows for users

The network undoes the kinds of damage it was shown. The authors list where
Real-ESRGAN still struggles:

- straight lines, especially on buildings and indoors, can come out **twisted**
  because of aliasing;
- GAN training sometimes leaves **unpleasant artifacts**;
- damage unlike anything in training may not be removed, and can be **made
  worse**.

So if a picture comes out badly, its damage may be outside the model's
experience. A little [pre-editing](../practice/editing.md), or a different model,
sometimes helps.
