//! Everything between an image file and an enhanced one.
//!
//! [`job::enhance_file`] is the whole pipeline: [`decode`], choose a [`device`],
//! upscale in tiles ([`tile`]), pass [`rows`] through resampling and
//! transparency, and [`encode`] them with the [`metadata`] worth keeping.
pub mod bench;
pub mod decode;
pub mod device;
pub mod edit;
pub mod encode;
mod error;
pub mod heif;
pub mod job;
pub mod metadata;
pub mod models;
pub mod rows;
pub mod tile;

pub use error::{Error, Result};
pub use eyerobot_ncnn::{cpu_threads, gpu_memory_mib, gpus, Device, Gpu, Model};

/// Packed 8-bit RGB pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}
