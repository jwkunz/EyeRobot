//! Splits an image into tiles so that any size fits in memory.
use crate::{Error, Model, Rgb};

/// Context pixels added around each tile and cropped from its output.
pub const PAD: usize = 10;

/// Reflects an out-of-range coordinate back into `0..len` without repeating the
/// edge pixel, as upstream's preprocessing shader does. The clamp covers images
/// smaller than the padding.
fn mirror(i: isize, len: usize) -> usize {
    let last = len as isize - 1;
    (last - (i.abs() - last).abs()).clamp(0, last) as usize
}

pub fn tile_count(width: usize, height: usize, tile: usize) -> usize {
    width.div_ceil(tile) * height.div_ceil(tile)
}

/// Upscales `input` in square tiles of side `tile`. `progress` is called with
/// (finished, total) after each one.
pub fn enhance(
    model: &mut Model,
    input: &Rgb,
    tile: usize,
    mut progress: impl FnMut(usize, usize),
) -> Result<Rgb, Error> {
    let (w, h, scale) = (input.width, input.height, model.scale());
    if tile == 0 || w == 0 || h == 0 || input.data.len() != w * h * 3 {
        return Err(Error::BadTile);
    }
    let total = tile_count(w, h, tile);
    let mut done = 0;
    let mut out = vec![0u8; w * scale * h * scale * 3];
    for y0 in (0..h).step_by(tile) {
        for x0 in (0..w).step_by(tile) {
            let (cw, ch) = (tile.min(w - x0), tile.min(h - y0));
            let (tw, th) = (cw + 2 * PAD, ch + 2 * PAD);

            // The tile plus its padding, mirroring pixels at the image borders.
            let mut buf = Vec::with_capacity(tw * th * 3);
            for ty in 0..th {
                let sy = mirror((y0 + ty) as isize - PAD as isize, h);
                for tx in 0..tw {
                    let sx = mirror((x0 + tx) as isize - PAD as isize, w);
                    buf.extend_from_slice(&input.data[(sy * w + sx) * 3..][..3]);
                }
            }

            let result = model.run(&buf, tw, th)?;
            let row = cw * scale * 3;
            for oy in 0..ch * scale {
                let from = ((oy + PAD * scale) * tw * scale + PAD * scale) * 3;
                let to = ((y0 * scale + oy) * w * scale + x0 * scale) * 3;
                out[to..to + row].copy_from_slice(&result[from..from + row]);
            }
            done += 1;
            progress(done, total);
        }
    }
    Ok(Rgb {
        width: w * scale,
        height: h * scale,
        data: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_reflects_without_repeating_the_edge() {
        let got: Vec<usize> = (-3..8).map(|i| mirror(i, 5)).collect();
        assert_eq!(got, [3, 2, 1, 0, 1, 2, 3, 4, 3, 2, 1]);
    }

    #[test]
    fn mirror_stays_inside_tiny_images() {
        for len in 1..4 {
            for i in -20..20 {
                assert!(mirror(i, len) < len);
            }
        }
    }

    #[test]
    fn tiles_are_counted_including_partial_ones() {
        assert_eq!(tile_count(256, 256, 128), 4);
        assert_eq!(tile_count(257, 128, 128), 3);
        assert_eq!(tile_count(1, 1, 128), 1);
    }
}
