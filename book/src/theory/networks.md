# Neural networks for pictures

This chapter collects the few ideas needed to read the next one. Skip it if you
have taken a course in deep learning.

## Pictures as tensors

A color picture is an array of shape **H × W × 3**. Inside a network the third
dimension grows: a layer may hold H × W × 64 values, meaning 64 **feature maps**,
each a grid saying how strongly some pattern appears at each place.

## Convolution

A convolution slides a small window of weights, here 3 × 3, over its input. For
one output channel:

```text
out[y][x] = bias + Σ_c Σ_i Σ_j  w[c][i][j] · in[c][y+i][x+j]      i, j ∈ {−1, 0, 1}
```

Two properties make it suit pictures:

- **Locality.** A pixel's output depends on its neighbors.
- **Weight sharing.** The same weights apply everywhere, so an edge detector
  learned in one corner works in all of them.

A layer with `C_in` input and `C_out` output channels and a k × k window has
`C_in · C_out · k²` weights plus `C_out` biases. For 64 → 64 channels and 3 × 3
that is 36,928 numbers, whatever the picture's size.

Its cost grows with the picture: `H · W · C_in · C_out · k²` **multiply–accumulate
operations** (MACs). Note that doubling both H and W multiplies the cost by four.
That fact drives much of the design of super-resolution networks.

## Receptive field

One 3 × 3 convolution sees 3 × 3 pixels. A second, applied to its output, sees
5 × 5. In general, a stack of n such layers has a **receptive field** of
(2n + 1) × (2n + 1). It bounds how far away a pixel can be and still influence
the result.

## Activation functions

Convolution is linear, and a composition of linear maps is linear. Between layers
a non-linear function is applied to each value:

```text
ReLU(v)       = max(0, v)
LeakyReLU(v)  = v if v > 0, else 0.2·v
PReLU(v)      = v if v > 0, else a·v       a is learned, one per channel
```

Real-ESRGAN's large networks use LeakyReLU; its compact ones use PReLU.

## Residual connections

Instead of asking a block of layers to produce its output from scratch, add its
input back:

```text
out = x + F(x)
```

The block only has to learn a *correction*. Gradients also flow straight through
the addition during training, which is what makes very deep networks trainable.
Super-resolution uses the idea at every size, down to adding the network's output
to a plainly enlarged copy of the input.

## Training in one paragraph

A **loss** L measures how bad the output is. Backpropagation computes the
gradient ∂L/∂θ for every weight, and an optimizer (Real-ESRGAN uses Adam) nudges
the weights against it, a small batch of examples at a time, hundreds of
thousands of times. Afterwards the weights are frozen. Using the network, called
**inference**, is only the forward computation, and is all that EyeRobot does.
