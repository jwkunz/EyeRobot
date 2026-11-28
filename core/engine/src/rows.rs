//! A picture delivered one row at a time, top to bottom.
//!
//! A 12-megapixel photo enhanced 4× is 576 MB of pixels. Passing rows from
//! stage to stage keeps only a strip of that in memory (requirement E-5).
use std::collections::VecDeque;

use crate::Result;

pub trait Rows {
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    /// Bytes per pixel: 1, 3 (RGB) or 4 (RGBA).
    fn channels(&self) -> usize;
    /// The next row. Calling more than `height()` times is a bug.
    fn next_row(&mut self) -> Result<&[u8]>;
}

/// Pixels already in memory.
pub struct Buffer {
    width: usize,
    height: usize,
    channels: usize,
    data: Vec<u8>,
    next: usize,
}

impl Buffer {
    pub fn new(width: usize, height: usize, channels: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), width * height * channels);
        Buffer {
            width,
            height,
            channels,
            data,
            next: 0,
        }
    }
}

impl Rows for Buffer {
    fn width(&self) -> usize {
        self.width
    }
    fn height(&self) -> usize {
        self.height
    }
    fn channels(&self) -> usize {
        self.channels
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        let stride = self.width * self.channels;
        let start = self.next * stride;
        self.next += 1;
        Ok(&self.data[start..start + stride])
    }
}

/// Which source pixels make up each output pixel along one axis, and how much.
struct Taps {
    first: usize,
    weights: Vec<f32>,
}

fn lanczos3(x: f32) -> f32 {
    let x = x.abs();
    if x < 1e-6 {
        1.0
    } else if x < 3.0 {
        let a = std::f32::consts::PI * x;
        3.0 * a.sin() * (a / 3.0).sin() / (a * a)
    } else {
        0.0
    }
}

/// Weights for a Lanczos-3 resample from `from` to `to` pixels. When shrinking,
/// the filter widens so that detail is averaged away instead of aliasing.
fn taps(from: usize, to: usize) -> Vec<Taps> {
    let step = from as f32 / to as f32;
    let stretch = step.max(1.0);
    let reach = 3.0 * stretch;
    (0..to)
        .map(|i| {
            let centre = (i as f32 + 0.5) * step;
            let low = (centre - reach).floor() as isize;
            let high = (centre + reach).ceil() as isize;
            let clamp = |j: isize| j.clamp(0, from as isize - 1) as usize;
            let first = clamp(low);
            let mut weights = vec![0.0f32; clamp(high) - first + 1];
            // Weights that fall outside the picture go to its edge pixel.
            for j in low..=high {
                weights[clamp(j) - first] += lanczos3((j as f32 + 0.5 - centre) / stretch);
            }
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|w| *w /= sum);
            Taps { first, weights }
        })
        .collect()
}

/// Resamples another source to a new size as rows arrive.
pub struct Resize<S> {
    source: S,
    columns: Vec<Taps>,
    lines: Vec<Taps>,
    /// Source rows already resampled horizontally, with their row numbers.
    window: VecDeque<(usize, Vec<f32>)>,
    read: usize,
    next: usize,
    out: Vec<u8>,
}

impl<S: Rows> Resize<S> {
    pub fn new(source: S, width: usize, height: usize) -> Self {
        Resize {
            columns: taps(source.width(), width),
            lines: taps(source.height(), height),
            out: vec![0; width * source.channels()],
            source,
            window: VecDeque::new(),
            read: 0,
            next: 0,
        }
    }
}

impl<S: Rows> Rows for Resize<S> {
    fn width(&self) -> usize {
        self.columns.len()
    }
    fn height(&self) -> usize {
        self.lines.len()
    }
    fn channels(&self) -> usize {
        self.source.channels()
    }

    fn next_row(&mut self) -> Result<&[u8]> {
        let channels = self.source.channels();
        let line = &self.lines[self.next];
        self.next += 1;
        while self.window.front().is_some_and(|(y, _)| *y < line.first) {
            self.window.pop_front();
        }
        while self.read < line.first + line.weights.len() {
            let row = self.source.next_row()?;
            let mut resampled = Vec::with_capacity(self.columns.len() * channels);
            for column in &self.columns {
                for c in 0..channels {
                    resampled.push(
                        column
                            .weights
                            .iter()
                            .enumerate()
                            .map(|(k, w)| w * f32::from(row[(column.first + k) * channels + c]))
                            .sum(),
                    );
                }
            }
            if self.read >= line.first {
                self.window.push_back((self.read, resampled));
            }
            self.read += 1;
        }
        for (i, value) in self.out.iter_mut().enumerate() {
            let sum: f32 = self
                .window
                .iter()
                .zip(&line.weights)
                .map(|((_, row), w)| w * row[i])
                .sum();
            *value = (sum + 0.5).clamp(0.0, 255.0) as u8;
        }
        Ok(&self.out)
    }
}

/// Joins RGB rows and one-channel alpha rows into RGBA (requirement IO-6).
pub struct WithAlpha<C, A> {
    colour: C,
    alpha: A,
    out: Vec<u8>,
}

impl<C: Rows, A: Rows> WithAlpha<C, A> {
    pub fn new(colour: C, alpha: A) -> Self {
        assert_eq!(
            (colour.width(), colour.height(), colour.channels()),
            (alpha.width(), alpha.height(), 3)
        );
        assert_eq!(alpha.channels(), 1);
        WithAlpha {
            out: vec![0; colour.width() * 4],
            colour,
            alpha,
        }
    }
}

impl<C: Rows, A: Rows> Rows for WithAlpha<C, A> {
    fn width(&self) -> usize {
        self.colour.width()
    }
    fn height(&self) -> usize {
        self.colour.height()
    }
    fn channels(&self) -> usize {
        4
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        let colour = self.colour.next_row()?;
        let alpha = self.alpha.next_row()?;
        for ((out, rgb), a) in self
            .out
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(colour.as_chunks::<3>().0)
            .zip(alpha)
        {
            out[..3].copy_from_slice(rgb);
            out[3] = *a;
        }
        Ok(&self.out)
    }
}

/// Lays RGBA over white, for formats without transparency.
pub struct OnWhite<S> {
    source: S,
    out: Vec<u8>,
}

impl<S: Rows> OnWhite<S> {
    pub fn new(source: S) -> Self {
        assert_eq!(source.channels(), 4);
        OnWhite {
            out: vec![0; source.width() * 3],
            source,
        }
    }
}

impl<S: Rows> Rows for OnWhite<S> {
    fn width(&self) -> usize {
        self.source.width()
    }
    fn height(&self) -> usize {
        self.source.height()
    }
    fn channels(&self) -> usize {
        3
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        let row = self.source.next_row()?;
        for (out, rgba) in self
            .out
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(row.as_chunks::<4>().0)
        {
            let a = u32::from(rgba[3]);
            for c in 0..3 {
                out[c] = ((u32::from(rgba[c]) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
        }
        Ok(&self.out)
    }
}

impl<T: Rows + ?Sized> Rows for Box<T> {
    fn width(&self) -> usize {
        (**self).width()
    }
    fn height(&self) -> usize {
        (**self).height()
    }
    fn channels(&self) -> usize {
        (**self).channels()
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        (**self).next_row()
    }
}

/// A small copy of a picture, gathered while its rows go by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thumbnail {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

/// Passes rows through unchanged, averaging square blocks of them into a
/// [`Thumbnail`] whose longer side is at most `limit`. Huge results can then be
/// shown without ever being read back.
pub struct Tap<'a, S> {
    source: S,
    /// Source pixels per thumbnail pixel, along each side.
    factor: usize,
    sums: Vec<u32>,
    gathered: usize,
    read: usize,
    into: &'a mut Thumbnail,
}

impl<'a, S: Rows> Tap<'a, S> {
    pub fn new(source: S, limit: usize, into: &'a mut Thumbnail) -> Self {
        let factor = source
            .width()
            .max(source.height())
            .div_ceil(limit.max(1))
            .max(1);
        *into = Thumbnail {
            width: source.width().div_ceil(factor),
            height: source.height().div_ceil(factor),
            channels: source.channels(),
            data: Vec::new(),
        };
        Tap {
            sums: vec![0; into.width * into.channels],
            source,
            factor,
            gathered: 0,
            read: 0,
            into,
        }
    }
}

impl<S: Rows> Rows for Tap<'_, S> {
    fn width(&self) -> usize {
        self.source.width()
    }
    fn height(&self) -> usize {
        self.source.height()
    }
    fn channels(&self) -> usize {
        self.source.channels()
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        let (width, height) = (self.source.width(), self.source.height());
        let channels = self.source.channels();
        let row = self.source.next_row()?;
        for (x, pixel) in row.chunks_exact(channels).enumerate() {
            let at = x / self.factor * channels;
            for (sum, &value) in self.sums[at..at + channels].iter_mut().zip(pixel) {
                *sum += u32::from(value);
            }
        }
        self.gathered += 1;
        self.read += 1;
        // The last block in either direction may be a partial one.
        if self.gathered == self.factor || self.read == height {
            for (i, sum) in self.sums.iter_mut().enumerate() {
                let x = i / channels * self.factor;
                let count = (self.factor.min(width - x) * self.gathered) as u32;
                self.into.data.push(((*sum + count / 2) / count) as u8);
                *sum = 0;
            }
            self.gathered = 0;
        }
        Ok(row)
    }
}

/// Reads every row into one buffer.
pub fn collect(source: &mut impl Rows) -> Result<Vec<u8>> {
    let mut data = Vec::with_capacity(source.width() * source.height() * source.channels());
    for _ in 0..source.height() {
        data.extend_from_slice(source.next_row()?);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resize(data: Vec<u8>, w: usize, h: usize, to_w: usize, to_h: usize) -> Vec<u8> {
        collect(&mut Resize::new(Buffer::new(w, h, 1, data), to_w, to_h)).unwrap()
    }

    #[test]
    fn a_flat_picture_stays_flat_at_any_size() {
        for (w, h) in [(3, 2), (12, 12), (31, 7), (1, 1)] {
            let out = resize(vec![200; 12 * 8], 12, 8, w, h);
            assert_eq!(out, vec![200; w * h], "to {w}x{h}");
        }
    }

    #[test]
    fn resizing_to_the_same_size_changes_nothing() {
        let data: Vec<u8> = (0..60u32).map(|i| (i * 37 % 251) as u8).collect();
        assert_eq!(resize(data.clone(), 10, 6, 10, 6), data);
    }

    #[test]
    fn shrinking_averages_fine_stripes_instead_of_picking_one() {
        let data: Vec<u8> = (0..64 * 4)
            .map(|i| if i % 2 == 0 { 0 } else { 255 })
            .collect();
        let out = resize(data, 64, 4, 16, 1);
        assert!(
            out[2..14].iter().all(|v| (110..=145).contains(v)),
            "{out:?}"
        );
    }

    #[test]
    fn a_tap_passes_rows_on_and_keeps_a_small_average() {
        let data: Vec<u8> = vec![0, 10, 20, 30, 40, 100, 110, 120, 130, 140, 7, 7, 7, 7, 9];
        let mut small = Thumbnail::default();
        let mut tap = Tap::new(Buffer::new(5, 3, 1, data.clone()), 3, &mut small);
        assert_eq!(collect(&mut tap).unwrap(), data);
        assert_eq!((small.width, small.height), (3, 2));
        assert_eq!(small.data, [55, 75, 90, 7, 7, 9]);
    }

    #[test]
    fn a_tap_keeps_small_pictures_whole() {
        let data: Vec<u8> = (0..24).collect();
        let mut small = Thumbnail::default();
        collect(&mut Tap::new(
            Buffer::new(4, 2, 3, data.clone()),
            100,
            &mut small,
        ))
        .unwrap();
        assert_eq!((small.width, small.height, small.data), (4, 2, data));
    }

    #[test]
    fn transparency_is_laid_over_white() {
        let rgba = Buffer::new(3, 1, 4, vec![0, 0, 0, 0, 10, 20, 30, 255, 0, 0, 0, 128]);
        let out = collect(&mut OnWhite::new(rgba)).unwrap();
        assert_eq!(out, [255, 255, 255, 10, 20, 30, 127, 127, 127]);
    }
}
