//! Timing a model on a device, comparably across machines.
use std::time::Instant;

use crate::{models::ModelInfo, tile, Device, Error, Rgb};

/// The input and tile sizes used by the feasibility spike, so that results can
/// be compared with `docs/feasibility.md`.
pub const SIDE: usize = 256;
pub const TILE: usize = 128;

pub struct Report {
    pub load_seconds: f64,
    pub run_seconds: f64,
    pub output: Rgb,
}

impl Report {
    /// Input megapixels per second.
    pub fn megapixels_per_second(&self) -> f64 {
        (SIDE * SIDE) as f64 / 1e6 / self.run_seconds
    }
}

pub fn run(
    model: &ModelInfo,
    device: Device,
    threads: usize,
    progress: impl FnMut(usize, usize),
) -> Result<Report, Error> {
    let input = sample(SIDE);
    let started = Instant::now();
    let mut loaded = model.load(device, threads)?;
    let load_seconds = started.elapsed().as_secs_f64();
    let started = Instant::now();
    let output = tile::enhance(&mut loaded, &input, TILE, progress)?;
    Ok(Report {
        load_seconds,
        run_seconds: started.elapsed().as_secs_f64(),
        output,
    })
}

/// A generated test picture with gradients, hard edges, fine detail and noise.
/// It is the same on every machine.
pub fn sample(side: usize) -> Rgb {
    let mut data = Vec::with_capacity(side * side * 3);
    let mut noise = 0x2545_f491u32;
    let s = side as i64;
    for y in 0..s {
        for x in 0..s {
            let (dx, dy) = (x - s / 2, y - s / 2);
            let d = dx * dx + dy * dy;
            let mut p = [x * 255 / s, y * 255 / s, 160];
            if d < (s / 3) * (s / 3) {
                p = [235, 225, 200]; // eye white
            }
            if d < (s / 6) * (s / 6) {
                let ring = if (d / (s / 8).max(1)) % 2 == 0 { 40 } else { 0 };
                p = [30 + ring, 110 + ring, 170 + ring]; // iris
            }
            if d < (s / 14) * (s / 14) {
                p = [12, 12, 16]; // pupil
            }
            if y > s * 7 / 8 && (x / 3) % 2 == 0 {
                p = [20, 20, 20]; // fine stripes
            }
            // xorshift: a little grain, as in a real photo.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = i64::from(noise % 13) - 6;
            data.extend(p.map(|c| (c + grain).clamp(0, 255) as u8));
        }
    }
    Rgb {
        width: side,
        height: side,
        data,
    }
}

/// Peak signal-to-noise ratio in dB between two equally sized images, capped at
/// 99 for identical ones. Used to spot a GPU that computes wrong pixels.
pub fn psnr(a: &Rgb, b: &Rgb) -> Option<f64> {
    if (a.width, a.height, a.data.len()) != (b.width, b.height, b.data.len()) || a.data.is_empty() {
        return None;
    }
    let sum: u64 = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)).pow(2))
        .sum();
    if sum == 0 {
        return Some(99.0);
    }
    let mse = sum as f64 / a.data.len() as f64;
    Some((10.0 * (255.0f64 * 255.0 / mse).log10()).min(99.0))
}
