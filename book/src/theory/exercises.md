# Exercises and further reading

## Exercises

1. **Counting.** A convolution maps 192 channels to 64 with a 3 × 3 window and a
   bias. How many parameters does it have? How many multiply–accumulates on a
   128 × 128 input?
2. **Receptive field.** Show that the compact network with N middle layers has a
   receptive field of (2N + 5) pixels on a side. Check it against the
   [table](generators.md).
3. **Why 48?** Explain why the compact network's last convolution has 48 output
   channels. How many would a 3× version need?
4. **Estimating time.** A Galaxy S21 enlarged a 12-megapixel photo with *Fast
   general* in about 162 seconds. Use the table to estimate its rate in MACs per
   second, then predict the time for *Best quality photo*. EyeRobot's own estimate
   from a small test on that phone's GPU was about 25 minutes. Give two reasons the
   predictions could differ.
5. **Blur or detail.** A pixel is 0 in half of the candidate originals and 255 in
   the other half. Which constant minimizes the expected squared error? What is
   special about the absolute error here?
6. **Tiling cost.** With tiles of side t and padding p, what fraction of the
   network's work is thrown away? Evaluate for t = 128 and t = 32 with p = 10.
7. **Experiment.** Enlarge a photo of printed text with each model using the
   [command line](../practice/command-line.md). Which letters are recovered, and
   which are invented? Then shrink a sharp photo yourself, enlarge it, and compare
   with the original.

## Further reading

- X. Wang, L. Xie, C. Dong, Y. Shan. *Real-ESRGAN: Training Real-World Blind
  Super-Resolution with Pure Synthetic Data*, 2021.
  [arXiv:2107.10833](https://arxiv.org/abs/2107.10833)
- X. Wang et al. *ESRGAN: Enhanced Super-Resolution Generative Adversarial
  Networks*, 2018. [arXiv:1809.00219](https://arxiv.org/abs/1809.00219)
- Y. Blau, T. Michaeli. *The Perception-Distortion Tradeoff*, 2018.
  [arXiv:1711.06077](https://arxiv.org/abs/1711.06077)
- W. Shi et al. *Real-Time Single Image and Video Super-Resolution Using an
  Efficient Sub-Pixel Convolutional Neural Network*, 2016.
  [arXiv:1609.05158](https://arxiv.org/abs/1609.05158)
- I. Goodfellow et al. *Generative Adversarial Nets*, 2014.
  [arXiv:1406.2661](https://arxiv.org/abs/1406.2661)
- Source code: [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN),
  [BasicSR](https://github.com/XPixelGroup/BasicSR),
  [ncnn](https://github.com/Tencent/ncnn),
  [EyeRobot](https://github.com/jwkunz/EyeRobot).

The pictures in this part are drawn and measured by
[`figures.py`](https://github.com/jwkunz/EyeRobot/blob/main/book/tools/figures.py).
