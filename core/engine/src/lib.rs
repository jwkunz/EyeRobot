//! Everything between a decoded image and an enhanced one.
//!
//! M0 scope: the bundled models, tiling, and timing. Files, metadata, denoise
//! blending and device choice arrive with M1.
pub mod bench;
pub mod models;
pub mod tile;

pub use eyerobot_ncnn::{cpu_threads, gpus, Device, Error, Gpu, Model};

/// Packed 8-bit RGB pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}
