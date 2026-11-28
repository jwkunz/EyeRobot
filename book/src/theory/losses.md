# Training: what "good" means

A network learns whatever its loss rewards. The history of super-resolution is
largely a search for a better definition of "good".

![A training step: a sharp photo is degraded, the generator restores it, and three losses compare the result with the original](../images/training.svg)

## Pixel loss, and why it blurs

The obvious loss compares pixels:

```text
L1 = (1/N) · Σ |G(x)ᵢ − yᵢ|
```

Remember that many sharp pictures fit one small input. Suppose half of them have
a thin line one pixel to the left and half one pixel to the right. To minimize
the average error, the best single answer is a smear covering both. Pixel losses
therefore produce **smooth results**, however large the network.

## Perceptual loss: compare features, not pixels

Take a network already trained to recognize objects (VGG19) and run both the
result and the original through it. Compare their internal feature maps φ:

```text
L_percep = Σ_l  w_l · ‖ φ_l(G(x)) − φ_l(y) ‖₁
```

Features respond to textures and shapes more than to exact positions, so a brick
wall shifted by a pixel is forgiven while a blurred one is not. Real-ESRGAN uses
five layers, `conv1`…`conv5`, with weights 0.1, 0.1, 1, 1, 1, taken **before** the
activation function. ESRGAN showed that after activation most deep features are
zero, giving a weak training signal and less consistent brightness.

## Adversarial loss: a critic

A **generative adversarial network (GAN)** adds a second network, the
**discriminator** D, which is trained to tell real photographs from generated
ones. The generator is rewarded for fooling it:

```text
D tries to maximize   log D(y) + log (1 − D(G(x)))
G tries to minimize   − log D(G(x))
```

The two are updated alternately. As D learns to spot smoothness as a giveaway, G
learns to produce grain, hair and edges that pass as real. This is the part that
creates crisp texture, and also the part that can invent things.

(This is the idea in its plain form. The ESRGAN paper uses a *relativistic*
discriminator, asking whether a real image looks more real than a fake one;
Real-ESRGAN's published training configuration uses the standard GAN loss.)

### A U-Net discriminator

Real-ESRGAN's damaged inputs vary enormously, so its critic must be stronger and
more precise than ESRGAN's. It is a **U-Net**: it shrinks the picture to
understand context, grows it back, and joins matching sizes with skip
connections. Its output is a **realness value for every pixel**, so the generator
is told *where* the result looks wrong, not just that it does.

A stronger critic makes training less stable. **Spectral normalization** limits
how sharply each of the discriminator's layers can change its output, which
steadies training and also reduces over-sharp artifacts.

## Putting it together

```text
L = 1.0 · L1  +  1.0 · L_percep  +  0.1 · L_adversarial
```

The pixel term anchors colors and layout, the perceptual term shapes texture,
and the critic, with a small weight, pushes towards realism.

## Two stages

1. **Real-ESRNet.** Train the generator with L1 alone, starting from ESRGAN's
   weights (1,000,000 iterations, learning rate 2 × 10⁻⁴). The result is faithful
   and smooth.
2. **Real-ESRGAN.** Starting from that, train with all three losses (400,000
   iterations, learning rate 1 × 10⁻⁴).

Starting a GAN from a competent generator avoids a bad beginning, in which the
critic wins instantly and gives no useful guidance.

Other details from the paper and configuration: training patches of 256 × 256
pixels, batches of 48 on four GPUs, the DIV2K, Flickr2K and OutdoorSceneTraining
datasets, and an **exponential moving average** of the weights (decay 0.999),
which smooths out the jitter of training. The target pictures are also
**sharpened** slightly for the pixel and perceptual losses, which the authors
found gives a better balance of crispness against halos than sharpening the
results afterwards.

## Blending two networks

ESRGAN noticed that the weights of a smooth network and a sharp one, trained one
from the other, can be mixed directly:

```text
θ = (1 − α) · θ_smooth + α · θ_sharp
```

Every α from 0 to 1 gives a working network. The **Denoise** slider of the *Fast
general* model is this technique, applied to two released sets of weights that
differ in how strongly they remove noise:

![The same wall at denoise strengths 0, 0.5 and 1: grain and fine marks fade as the strength rises](../images/denoise.png)

Averaging the *output pictures* instead would give a double exposure of grainy and
smooth. Averaging the *weights* gives a network that behaves in between.
