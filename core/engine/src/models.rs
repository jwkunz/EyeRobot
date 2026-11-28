//! The models bundled into the program (requirement C-4).
use crate::{Device, Error, Model};

pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub scale: usize,
    /// Takes minutes, not seconds, even for small pictures.
    pub slow: bool,
    param: &'static str,
    weights: &'static [u8],
}

macro_rules! model {
    ($id:literal, $name:literal, $scale:literal, $slow:literal) => {
        ModelInfo {
            id: $id,
            name: $name,
            scale: $scale,
            slow: $slow,
            param: include_str!(concat!("../../../third_party/models/", $id, ".param")),
            weights: include_bytes!(concat!("../../../third_party/models/", $id, ".bin")),
        }
    };
}

/// The first entry is the default (requirement M-5).
pub static MODELS: [ModelInfo; 7] = [
    model!("realesr-general-x4v3", "Fast general", 4, false),
    model!(
        "realesr-general-wdn-x4v3",
        "Fast general, weak denoise",
        4,
        false
    ),
    model!("realesr-animevideov3-x2", "Anime video 2×", 2, false),
    model!("realesr-animevideov3-x3", "Anime video 3×", 3, false),
    model!("realesr-animevideov3-x4", "Anime video 4×", 4, false),
    model!("realesrgan-x4plus-anime", "Anime / art", 4, true),
    model!("realesrgan-x4plus", "Best quality photo", 4, true),
];

pub fn find(id: &str) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.id == id)
}

impl ModelInfo {
    pub fn load(&self, device: Device, threads: usize) -> Result<Model, Error> {
        Model::load(self.param, self.weights, self.scale, device, threads)
    }
}
