//! Traditional photo adjustments, applied before or after enhancement.
//!
//! Edits are a recipe, not a change to a file: the same [`Edits`] applied to a
//! small copy gives the on-screen preview, and applied to the full picture gives
//! the saved result. Stages run in a fixed order:
//!
//! shape (rotate, flip, crop) → noise reduction → light and color → filter →
//! sharpening
//!
//! Everything works on [`Rows`], so huge results need not be held in memory,
//! except where turning the picture over requires it.
use std::collections::VecDeque;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    rows::{self, Buffer, Rows, Tap, Thumbnail},
    Error, Result,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    None,
    /// Black and white.
    Mono,
    /// Black and white with deep shadows.
    Noir,
    Sepia,
    Vintage,
    Vivid,
    Fade,
    Warm,
    Cool,
    /// Darkened corners.
    Vignette,
}

/// The part of the picture to keep, as fractions of its width and height after
/// rotating and flipping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edits {
    /// Quarter turns clockwise.
    pub rotate: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    pub crop: Option<Crop>,
    /// These four run from -1 to 1; 0 changes nothing.
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub warmth: f32,
    pub filter: Filter,
    /// How strongly the filter applies, 0 to 1.
    pub strength: f32,
    /// 0 to 1.
    pub sharpen: f32,
    /// Noise reduction, 0 to 1.
    pub noise: f32,
}

impl Default for Edits {
    fn default() -> Self {
        Edits {
            rotate: 0,
            flip_h: false,
            flip_v: false,
            crop: None,
            exposure: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            warmth: 0.0,
            filter: Filter::None,
            strength: 1.0,
            sharpen: 0.0,
            noise: 0.0,
        }
    }
}

/// A crop in whole pixels: left, top, width, height.
type Area = (usize, usize, usize, usize);

impl Edits {
    /// Whether these edits leave every picture as it is.
    pub fn is_none(&self) -> bool {
        !self.reshapes() && !self.recolours() && self.sharpen == 0.0 && self.noise == 0.0
    }

    fn reshapes(&self) -> bool {
        !self.rotate.is_multiple_of(4) || self.flip_h || self.flip_v || self.crop.is_some()
    }

    fn recolours(&self) -> bool {
        [self.exposure, self.contrast, self.saturation, self.warmth] != [0.0; 4]
            || (self.filter != Filter::None && self.strength > 0.0)
    }

    /// Only the turning, flipping and cropping: what moves picture about. Another
    /// version of the same picture given these stays aligned with it.
    pub fn shape_only(&self) -> Edits {
        Edits {
            rotate: self.rotate,
            flip_h: self.flip_h,
            flip_v: self.flip_v,
            crop: self.crop,
            ..Edits::default()
        }
    }

    pub fn check(&self) -> Result<()> {
        let signed = [self.exposure, self.contrast, self.saturation, self.warmth];
        let unsigned = [self.strength, self.sharpen, self.noise];
        let fine = signed.iter().all(|v| (-1.0..=1.0).contains(v))
            && unsigned.iter().all(|v| (0.0..=1.0).contains(v))
            && self.crop.is_none_or(|c| {
                [c.x, c.y].iter().all(|v| (0.0..1.0).contains(v))
                    && [c.width, c.height].iter().all(|v| *v > 0.0 && *v <= 1.0)
            });
        if fine {
            Ok(())
        } else {
            Err(Error::Invalid("an edit setting is out of range".into()))
        }
    }

    /// The picture's size after rotating, before cropping.
    fn turned(&self, width: usize, height: usize) -> (usize, usize) {
        if self.rotate % 2 == 1 {
            (height, width)
        } else {
            (width, height)
        }
    }

    fn area(&self, width: usize, height: usize) -> Area {
        let (w, h) = self.turned(width, height);
        let Some(crop) = self.crop else {
            return (0, 0, w, h);
        };
        let span = |start: f32, length: f32, full: usize| {
            let from = ((start * full as f32).round() as usize).min(full - 1);
            let size = ((length * full as f32).round() as usize).clamp(1, full - from);
            (from, size)
        };
        let (x, cw) = span(crop.x, crop.width, w);
        let (y, ch) = span(crop.y, crop.height, h);
        (x, y, cw, ch)
    }

    /// The size of the result for a picture of this size.
    pub fn size(&self, width: usize, height: usize) -> (usize, usize) {
        let (_, _, w, h) = self.area(width, height);
        (w, h)
    }
}

/// Rotating, flipping and cropping.
struct Shape<'a> {
    source: Box<dyn Rows + 'a>,
    edits: Edits,
    area: Area,
    /// The whole source, held only if rows are needed out of order.
    whole: Option<Vec<u8>>,
    read: usize,
    current: Vec<u8>,
    next: usize,
    out: Vec<u8>,
}

impl Rows for Shape<'_> {
    fn width(&self) -> usize {
        self.area.2
    }
    fn height(&self) -> usize {
        self.area.3
    }
    fn channels(&self) -> usize {
        self.source.channels()
    }

    fn next_row(&mut self) -> Result<&[u8]> {
        let (w, h, channels) = (
            self.source.width(),
            self.source.height(),
            self.source.channels(),
        );
        let (turned_w, turned_h) = self.edits.turned(w, h);
        let (left, top, out_w, _) = self.area;
        let turn = self.edits.rotate % 4;
        let row = top + self.next;
        self.next += 1;
        // Only turning or turning over needs rows out of order.
        let in_order = turn == 0 && !self.edits.flip_v;
        if in_order {
            while self.read <= row {
                let next = self.source.next_row()?;
                self.current.clear();
                self.current.extend_from_slice(next);
                self.read += 1;
            }
        } else if self.whole.is_none() {
            let mut whole = Vec::with_capacity(w * h * channels);
            for _ in 0..h {
                whole.extend_from_slice(self.source.next_row()?);
            }
            self.whole = Some(whole);
        }
        for ox in 0..out_w {
            // Undo the flips, then the rotation, to find the source pixel.
            let mut x = left + ox;
            let mut y = row;
            if self.edits.flip_h {
                x = turned_w - 1 - x;
            }
            if self.edits.flip_v {
                y = turned_h - 1 - y;
            }
            let (sx, sy) = match turn {
                1 => (y, h - 1 - x),
                2 => (w - 1 - x, h - 1 - y),
                3 => (w - 1 - y, x),
                _ => (x, y),
            };
            let from = match &self.whole {
                Some(whole) => &whole[(sy * w + sx) * channels..][..channels],
                None => &self.current[sx * channels..][..channels],
            };
            self.out[ox * channels..][..channels].copy_from_slice(from);
        }
        Ok(&self.out)
    }
}

fn shape<'a>(source: Box<dyn Rows + 'a>, edits: &Edits) -> Box<dyn Rows + 'a> {
    let area = edits.area(source.width(), source.height());
    Box::new(Shape {
        out: vec![0; area.2 * source.channels()],
        source,
        edits: edits.clone(),
        area,
        whole: None,
        read: 0,
        current: Vec::new(),
        next: 0,
    })
}

fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn saturate(c: [f32; 3], factor: f32) -> [f32; 3] {
    let grey = luminance(c);
    c.map(|v| grey + (v - grey) * factor)
}

fn stretch(c: [f32; 3], factor: f32) -> [f32; 3] {
    c.map(|v| (v - 0.5) * factor + 0.5)
}

/// Darkness towards the corners: 0 at the middle, rising from about half way.
/// `u` and `v` run from -1 to 1 across the picture.
fn corners(u: f32, v: f32) -> f32 {
    let distance = ((u * u + v * v) / 2.0).sqrt();
    let t = ((distance - 0.35) / 0.65).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn filtered(filter: Filter, c: [f32; 3], u: f32, v: f32) -> [f32; 3] {
    let [r, g, b] = c;
    match filter {
        Filter::None => c,
        Filter::Mono => [luminance(c); 3],
        Filter::Noir => stretch([luminance(c) * 0.94; 3], 1.45),
        Filter::Sepia => [
            0.393 * r + 0.769 * g + 0.189 * b,
            0.349 * r + 0.686 * g + 0.168 * b,
            0.272 * r + 0.534 * g + 0.131 * b,
        ],
        Filter::Vintage => {
            let soft = saturate(c, 0.7);
            let aged = [
                0.08 + soft[0] * 0.9,
                0.06 + soft[1] * 0.86,
                0.07 + soft[2] * 0.74,
            ];
            let shade = 1.0 - 0.35 * corners(u, v);
            aged.map(|v| v * shade)
        }
        Filter::Vivid => stretch(saturate(c, 1.4), 1.15),
        Filter::Fade => saturate(c, 0.75).map(|v| 0.12 + v * 0.8),
        Filter::Warm => [r * 1.1 + 0.02, g * 1.02, b * 0.86],
        Filter::Cool => [r * 0.88, g * 1.0, b * 1.1 + 0.02],
        Filter::Vignette => {
            let shade = 1.0 - 0.7 * corners(u, v);
            c.map(|v| v * shade)
        }
    }
}

/// Light, color and filter: each pixel on its own.
struct Tone<'a> {
    source: Box<dyn Rows + 'a>,
    /// Exposure, warmth and contrast for each channel's 256 values.
    curves: [[f32; 256]; 3],
    saturation: f32,
    filter: Filter,
    strength: f32,
    next: usize,
    out: Vec<u8>,
}

fn curves(edits: &Edits) -> [[f32; 256]; 3] {
    // Exposure works on light, not on the stored values: up to 1.5 stops.
    let gain = 2f32.powf(edits.exposure * 1.5 / 2.2);
    let warmth = [1.0 + 0.18 * edits.warmth, 1.0, 1.0 - 0.18 * edits.warmth];
    let contrast = if edits.contrast < 0.0 {
        1.0 + 0.8 * edits.contrast
    } else {
        1.0 / (1.0 - 0.65 * edits.contrast)
    };
    warmth.map(|channel| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.0 * gain * channel;
            (v.min(1.0) - 0.5) * contrast + 0.5
        })
    })
}

impl Rows for Tone<'_> {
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
        let (w, h, channels) = (
            self.source.width(),
            self.source.height(),
            self.source.channels(),
        );
        let row = self.source.next_row()?;
        let across = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let v = across(self.next, h);
        self.next += 1;
        for (x, (out, pixel)) in self
            .out
            .chunks_exact_mut(channels)
            .zip(row.chunks_exact(channels))
            .enumerate()
        {
            let lit =
                std::array::from_fn(|c| self.curves[c][usize::from(pixel[c])].clamp(0.0, 1.0));
            let coloured = saturate(lit, self.saturation);
            let styled = filtered(self.filter, coloured, across(x, w), v);
            for c in 0..3 {
                let mixed = coloured[c] + (styled[c] - coloured[c]) * self.strength;
                out[c] = (mixed * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            }
            if channels == 4 {
                out[3] = pixel[3];
            }
        }
        Ok(&self.out)
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// Averages neighbours of similar brightness, so that edges stay sharp.
    Denoise(f32),
    /// Unsharp mask: adds back the difference from a blurred copy.
    Sharpen(f32),
}

/// Rows computed together, in parallel.
const BATCH: usize = 32;

/// A stage that looks at each pixel's neighbours.
struct Window<'a> {
    source: Box<dyn Rows + 'a>,
    kind: Kind,
    /// Distance between the samples, in pixels. It grows with the picture, so
    /// that a preview looks like the full-size result.
    spacing: usize,
    /// For noise reduction: a neighbour's weight by difference in brightness.
    likeness: [f32; 256],
    /// Source rows still needed, the first being row `first`.
    held: VecDeque<Vec<u8>>,
    first: usize,
    done: Vec<u8>,
    done_from: usize,
    next: usize,
}

impl Window<'_> {
    fn reach(&self) -> usize {
        match self.kind {
            Kind::Denoise(_) => 2 * self.spacing,
            Kind::Sharpen(_) => self.spacing,
        }
    }

    fn compute(&mut self, from: usize) -> Result<()> {
        let (w, h, channels) = (
            self.source.width(),
            self.source.height(),
            self.source.channels(),
        );
        let reach = self.reach();
        let rows = BATCH.min(h - from);
        let needed_from = from.saturating_sub(reach);
        while self.first < needed_from {
            self.held.pop_front();
            self.first += 1;
        }
        let needed_to = (from + rows + reach).min(h);
        while self.first + self.held.len() < needed_to {
            let row = self.source.next_row()?.to_vec();
            self.held.push_back(row);
        }

        let (held, first) = (&self.held, self.first);
        let (kind, spacing, likeness) = (self.kind, self.spacing as isize, &self.likeness);
        let at = |x: isize, y: isize| -> &[u8] {
            let y = y.clamp(0, h as isize - 1) as usize;
            let x = x.clamp(0, w as isize - 1) as usize;
            &held[y - first][x * channels..][..channels]
        };
        let grey =
            |p: &[u8]| (54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])) >> 8;
        self.done.resize(rows * w * channels, 0);
        self.done
            .par_chunks_mut(w * channels)
            .enumerate()
            .for_each(|(i, out)| {
                let y = (from + i) as isize;
                for (x, pixel) in out.chunks_exact_mut(channels).enumerate() {
                    let x = x as isize;
                    let centre = at(x, y);
                    pixel.copy_from_slice(centre);
                    match kind {
                        Kind::Denoise(_) => {
                            let middle = grey(centre);
                            let mut sums = [0.0f32; 3];
                            let mut total = 0.0;
                            for dy in -2..=2 {
                                for dx in -2..=2 {
                                    let p = at(x + dx * spacing, y + dy * spacing);
                                    let weight = likeness[grey(p).abs_diff(middle) as usize];
                                    total += weight;
                                    for c in 0..3 {
                                        sums[c] += weight * f32::from(p[c]);
                                    }
                                }
                            }
                            for c in 0..3 {
                                pixel[c] = (sums[c] / total + 0.5) as u8;
                            }
                        }
                        Kind::Sharpen(amount) => {
                            let mut sums = [0u32; 3];
                            for (dy, wy) in [(-1, 1), (0, 2), (1, 1)] {
                                for (dx, wx) in [(-1, 1), (0, 2), (1, 1)] {
                                    let p = at(x + dx * spacing, y + dy * spacing);
                                    for c in 0..3 {
                                        sums[c] += wx * wy * u32::from(p[c]);
                                    }
                                }
                            }
                            for c in 0..3 {
                                let v = f32::from(centre[c]);
                                let blurred = sums[c] as f32 / 16.0;
                                let sharpened = v + amount * 1.8 * (v - blurred);
                                pixel[c] = (sharpened + 0.5).clamp(0.0, 255.0) as u8;
                            }
                        }
                    }
                }
            });
        self.done_from = from;
        Ok(())
    }
}

impl Rows for Window<'_> {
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
        let stride = self.width() * self.channels();
        if self.next >= self.done_from + self.done.len() / stride {
            self.compute(self.next)?;
        }
        let start = (self.next - self.done_from) * stride;
        self.next += 1;
        Ok(&self.done[start..start + stride])
    }
}

fn window<'a>(source: Box<dyn Rows + 'a>, kind: Kind) -> Box<dyn Rows + 'a> {
    let long = source.width().max(source.height());
    let likeness = match kind {
        Kind::Denoise(amount) => {
            let tolerance = 3.0 + 30.0 * amount;
            std::array::from_fn(|d| (-((d as f32 / tolerance).powi(2)) / 2.0).exp())
        }
        Kind::Sharpen(_) => [0.0; 256],
    };
    Box::new(Window {
        source,
        kind,
        spacing: ((long + 800) / 1600).max(1),
        likeness,
        held: VecDeque::new(),
        first: 0,
        done: Vec::new(),
        done_from: 0,
        next: 0,
    })
}

/// Applies `edits` to a picture delivered as RGB or RGBA rows.
pub fn apply<'a>(source: Box<dyn Rows + 'a>, edits: &Edits) -> Result<Box<dyn Rows + 'a>> {
    edits.check()?;
    let mut rows = source;
    if edits.reshapes() {
        rows = shape(rows, edits);
    }
    if edits.noise > 0.0 {
        rows = window(rows, Kind::Denoise(edits.noise));
    }
    if edits.recolours() {
        rows = Box::new(Tone {
            out: vec![0; rows.width() * rows.channels()],
            source: rows,
            curves: curves(edits),
            saturation: 1.0 + edits.saturation,
            filter: edits.filter,
            strength: if edits.filter == Filter::None {
                0.0
            } else {
                edits.strength
            },
            next: 0,
        });
    }
    if edits.sharpen > 0.0 {
        rows = window(rows, Kind::Sharpen(edits.sharpen));
    }
    Ok(rows)
}

/// A copy of `picture` with neither side longer than `limit`, with `edits`
/// applied: what the screen shows while editing.
pub fn preview(picture: &Thumbnail, edits: &Edits, limit: usize) -> Result<Thumbnail> {
    let source = Buffer::new(
        picture.width,
        picture.height,
        picture.channels,
        picture.data.clone(),
    );
    let mut small = Thumbnail::default();
    rows::collect(&mut Tap::new(source, limit, &mut small))?;
    if edits.is_none() {
        return Ok(small);
    }
    let source = Buffer::new(small.width, small.height, small.channels, small.data);
    let mut edited = apply(Box::new(source), edits)?;
    Ok(Thumbnail {
        width: edited.width(),
        height: edited.height(),
        channels: edited.channels(),
        data: rows::collect(&mut edited)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{imageops, RgbImage};

    /// Every pixel different, so that a misplaced one shows.
    fn picture(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x * 9) as u8, (y * 13) as u8, (x + y * 3) as u8])
        })
    }

    fn run(image: &RgbImage, edits: &Edits) -> RgbImage {
        let (w, h) = (image.width() as usize, image.height() as usize);
        let source = Buffer::new(w, h, 3, image.as_raw().clone());
        let mut out = apply(Box::new(source), edits).unwrap();
        let (w, h) = (out.width() as u32, out.height() as u32);
        assert_eq!(
            (w as usize, h as usize),
            edits.size(image.width() as usize, image.height() as usize)
        );
        RgbImage::from_raw(w, h, rows::collect(&mut out).unwrap()).unwrap()
    }

    #[test]
    fn the_shape_of_edits_leaves_colour_and_detail_out() {
        let edits = Edits {
            rotate: 1,
            flip_h: true,
            crop: Some(Crop {
                x: 0.1,
                y: 0.2,
                width: 0.5,
                height: 0.5,
            }),
            exposure: 0.4,
            filter: Filter::Sepia,
            sharpen: 0.7,
            ..Edits::default()
        };
        let shape = edits.shape_only();
        assert_eq!(shape.size(40, 30), edits.size(40, 30));
        assert_eq!(
            (shape.rotate, shape.flip_h, shape.crop),
            (1, true, edits.crop)
        );
        assert!(!shape.recolours() && shape.sharpen == 0.0);
    }

    #[test]
    fn turning_and_flipping_match_another_library() {
        let source = picture(7, 5);
        for rotate in 0..4 {
            for (flip_h, flip_v) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut want = match rotate {
                    1 => imageops::rotate90(&source),
                    2 => imageops::rotate180(&source),
                    3 => imageops::rotate270(&source),
                    _ => source.clone(),
                };
                if flip_h {
                    want = imageops::flip_horizontal(&want);
                }
                if flip_v {
                    want = imageops::flip_vertical(&want);
                }
                let crop = Crop {
                    x: 0.2,
                    y: 0.4,
                    width: 0.6,
                    height: 0.6,
                };
                let edits = Edits {
                    rotate,
                    flip_h,
                    flip_v,
                    ..Edits::default()
                };
                assert_eq!(run(&source, &edits), want, "{rotate} {flip_h} {flip_v}");
                let cropped = run(
                    &source,
                    &Edits {
                        crop: Some(crop),
                        ..edits.clone()
                    },
                );
                let (w, h) = (want.width() as f32, want.height() as f32);
                let expected = imageops::crop_imm(
                    &want,
                    (0.2 * w).round() as u32,
                    (0.4 * h).round() as u32,
                    cropped.width(),
                    cropped.height(),
                )
                .to_image();
                assert_eq!(cropped, expected, "cropped {rotate} {flip_h} {flip_v}");
            }
        }
    }

    #[test]
    fn no_edits_change_nothing() {
        let source = picture(9, 9);
        assert!(Edits::default().is_none());
        assert_eq!(run(&source, &Edits::default()), source);
    }

    #[test]
    fn sliders_move_the_picture_the_expected_way() {
        let source = RgbImage::from_pixel(8, 8, image::Rgb([160, 100, 80]));
        let pixel = |edits: Edits| run(&source, &edits).get_pixel(3, 3).0;
        let base = Edits::default;
        assert!(
            pixel(Edits {
                exposure: 0.5,
                ..base()
            })[1]
                > 100
        );
        assert!(
            pixel(Edits {
                exposure: -0.5,
                ..base()
            })[1]
                < 100
        );
        assert!(
            pixel(Edits {
                warmth: 0.8,
                ..base()
            })[0]
                > 160
        );
        let grey = pixel(Edits {
            saturation: -1.0,
            ..base()
        });
        assert!(grey[0] == grey[1] && grey[1] == grey[2]);
        assert!(
            pixel(Edits {
                contrast: 0.5,
                ..base()
            })[2]
                < 80
        );
    }

    #[test]
    fn every_filter_works_and_its_strength_fades_it() {
        let source = picture(12, 10);
        for filter in [
            Filter::Mono,
            Filter::Noir,
            Filter::Sepia,
            Filter::Vintage,
            Filter::Vivid,
            Filter::Fade,
            Filter::Warm,
            Filter::Cool,
            Filter::Vignette,
        ] {
            let full = Edits {
                filter,
                ..Edits::default()
            };
            assert_ne!(run(&source, &full), source, "{filter:?}");
            let off = Edits {
                strength: 0.0,
                ..full
            };
            assert_eq!(run(&source, &off), source, "{filter:?}");
        }
    }

    #[test]
    fn neighbourhood_edits_keep_flat_areas_and_work_across_batches() {
        // Taller than two batches.
        let flat = RgbImage::from_pixel(5, 80, image::Rgb([90, 120, 30]));
        for edits in [
            Edits {
                sharpen: 1.0,
                ..Edits::default()
            },
            Edits {
                noise: 1.0,
                ..Edits::default()
            },
        ] {
            assert_eq!(run(&flat, &edits), flat);
        }
    }

    #[test]
    fn noise_reduction_smooths_grain_and_sharpening_adds_contrast() {
        let grain = RgbImage::from_fn(40, 70, |x, y| {
            image::Rgb([if (x + y) % 2 == 0 { 120 } else { 132 }; 3])
        });
        let spread = |image: &RgbImage| {
            let values = image.pixels().map(|p| i32::from(p.0[0]));
            values.clone().max().unwrap() - values.min().unwrap()
        };
        let smoothed = run(
            &grain,
            &Edits {
                noise: 1.0,
                ..Edits::default()
            },
        );
        assert!(spread(&smoothed) < spread(&grain) / 2);
        let crisp = run(
            &grain,
            &Edits {
                sharpen: 1.0,
                ..Edits::default()
            },
        );
        assert!(spread(&crisp) > spread(&grain));
    }
}
