//! Splits an image into tiles so that any size fits in memory.
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{
    rows::{self, Rows},
    Error, Model, Result, Rgb,
};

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

/// The enhanced picture, computed one band of tiles at a time as rows are asked
/// for.
pub struct Upscaled<'a> {
    model: &'a mut Model,
    input: &'a Rgb,
    tile: usize,
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(usize, usize),
    done: usize,
    band: Vec<u8>,
    /// The output row the band starts at, and how many rows it holds.
    band_top: usize,
    band_rows: usize,
    next: usize,
}

impl<'a> Upscaled<'a> {
    /// `progress` is called with (finished, total) after each tile. Setting
    /// `cancel` stops the work before the next tile (requirement E-7).
    pub fn new(
        model: &'a mut Model,
        input: &'a Rgb,
        tile: usize,
        cancel: &'a AtomicBool,
        progress: &'a mut dyn FnMut(usize, usize),
    ) -> Result<Self> {
        let (w, h) = (input.width, input.height);
        if tile == 0 || w == 0 || h == 0 || input.data.len() != w * h * 3 {
            return Err(Error::Model(eyerobot_ncnn::Error::BadTile));
        }
        Ok(Upscaled {
            model,
            input,
            tile,
            cancel,
            progress,
            done: 0,
            band: Vec::new(),
            band_top: 0,
            band_rows: 0,
            next: 0,
        })
    }

    fn compute_band(&mut self, y0: usize) -> Result<()> {
        let (w, h, tile) = (self.input.width, self.input.height, self.tile);
        let scale = self.model.scale();
        let total = tile_count(w, h, tile);
        let ch = tile.min(h - y0);
        self.band.resize(w * scale * ch * scale * 3, 0);
        for x0 in (0..w).step_by(tile) {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let cw = tile.min(w - x0);
            let (tw, th) = (cw + 2 * PAD, ch + 2 * PAD);

            // The tile plus its padding, mirroring pixels at the image borders.
            let mut buf = Vec::with_capacity(tw * th * 3);
            for ty in 0..th {
                let sy = mirror((y0 + ty) as isize - PAD as isize, h);
                for tx in 0..tw {
                    let sx = mirror((x0 + tx) as isize - PAD as isize, w);
                    buf.extend_from_slice(&self.input.data[(sy * w + sx) * 3..][..3]);
                }
            }

            let result = self.model.run(&buf, tw, th)?;
            let row = cw * scale * 3;
            for oy in 0..ch * scale {
                let from = ((oy + PAD * scale) * tw * scale + PAD * scale) * 3;
                let to = (oy * w * scale + x0 * scale) * 3;
                self.band[to..to + row].copy_from_slice(&result[from..from + row]);
            }
            self.done += 1;
            (self.progress)(self.done, total);
        }
        self.band_top = y0 * scale;
        self.band_rows = ch * scale;
        Ok(())
    }
}

impl Rows for Upscaled<'_> {
    fn width(&self) -> usize {
        self.input.width * self.model.scale()
    }
    fn height(&self) -> usize {
        self.input.height * self.model.scale()
    }
    fn channels(&self) -> usize {
        3
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        if self.next >= self.band_top + self.band_rows {
            self.compute_band(self.next / self.model.scale())?;
        }
        let stride = self.width() * 3;
        let start = (self.next - self.band_top) * stride;
        self.next += 1;
        Ok(&self.band[start..start + stride])
    }
}

/// Upscales `input` in square tiles of side `tile`, returning the whole result.
pub fn enhance(
    model: &mut Model,
    input: &Rgb,
    tile: usize,
    mut progress: impl FnMut(usize, usize),
) -> Result<Rgb> {
    let cancel = AtomicBool::new(false);
    let mut upscaled = Upscaled::new(model, input, tile, &cancel, &mut progress)?;
    let (width, height) = (upscaled.width(), upscaled.height());
    let data = rows::collect(&mut upscaled)?;
    Ok(Rgb {
        width,
        height,
        data,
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
