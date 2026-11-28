# Choosing settings

## Model

| Model | Use it for | Speed |
|-------|-----------|-------|
| **Fast general (photos)** | Photographs and video frames. The default, and the one with a Denoise slider | Fast |
| **Anime, fastest** | Cartoons and animation | Fastest |
| **Anime and art, slow** | Drawings, illustrations, flat artwork | About 5× slower than Fast general |
| **Best quality photo, very slow** | Important photographs | About 15× slower than Fast general |

Try the fast model first. Anime models smooth texture into flat color and crisp
lines, which suits drawings and usually spoils photographs.

## Size

**2×**, **3×** or **4×** the width and height. A 4× picture has sixteen times as
many pixels.

Most models always work at 4× internally and then shrink the result, so choosing
2× gives a smaller file but is not faster. (*Anime, fastest* has true 2× and 3×
versions.)

## Denoise

For *Fast general* only.

- **Toward 0:** keeps grain and fine texture, including noise.
- **0.5:** the starting point.
- **Toward 1:** removes grain, and with it some real detail. Surfaces can look
  waxy.

![The same part of a picture at denoise 0, 0.5 and 1](../images/denoise.png)

## What to expect

EyeRobot **invents plausible detail**. It sharpens edges, removes blockiness and
adds texture, but it cannot recover information the picture does not hold. Small
lettering and distant faces may come out as convincing nonsense. Do not rely on an
enhanced picture to identify a person, a number plate or text. The
[theory part](../theory/problem.md) explains why.
