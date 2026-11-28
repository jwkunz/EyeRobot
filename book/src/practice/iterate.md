# Repeat and decimate

After the first enhancement you can keep working on the result.

| Button | What it does |
|--------|--------------|
| **Repeat 4×** | Enhances the latest result again, using the settings shown above. The label follows the size you choose |
| **Decimate ½** | Halves the width and height, smoothing first so that no jagged patterns appear. Tap twice for a quarter |
| **Enhance** | Starts over from your original |

You can change the model, size or denoise strength between rounds.

## Keeping track

The panel under the result shows:

- the **net scale**: how many times wider and taller the picture is than where you
  started. Cropping does not change it;
- the size in pixels and **megapixels**;
- the **steps** taken, for example `4× → ½ → 4×`.

Steps are kept without loss. Quality is reduced only once, when the result is
converted to JPEG or WebP as you save it. There is no undo for a single step;
tap **Enhance** to begin again.

## Ideas

- **4× then ½ then ½** returns the picture to its original size with a cleaner
  look.
- **4× then ½** gives a 2× result that is often tidier than choosing 2× directly.
- Several rounds can drift towards a painted look.
  [Compare](saving.md#comparing-before-and-after) as you go.

## Limits

Time grows quickly: after a 4× round there are sixteen times as many pixels, so
repeating takes about sixteen times as long. Decimate first to keep rounds short.

No step may produce more than **300 megapixels**. When another round would,
**Repeat** is grayed out with the reason; **Decimate** or pick a smaller size.
Decimate works at any size, though very large pictures take a while.
