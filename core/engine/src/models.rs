//! The models bundled into the program (requirement C-4), and the four choices
//! a user is offered.
use std::borrow::Cow;

use crate::{Device, Error, Model, Result};

/// One ncnn model file pair.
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
    pub fn load(&self, device: Device, threads: usize) -> Result<Model> {
        Ok(Model::load(
            self.param,
            self.weights,
            self.scale,
            device,
            threads,
        )?)
    }
}

/// Where the fast general model's denoise slider starts (requirement M-7).
pub const DEFAULT_DENOISE: f32 = 0.5;

/// What a user picks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    General,
    AnimeVideo,
    Anime,
    Photo,
}

impl Choice {
    pub const ALL: [Choice; 4] = [
        Choice::General,
        Choice::AnimeVideo,
        Choice::Anime,
        Choice::Photo,
    ];

    /// The short name used on the command line and in settings.
    pub fn id(self) -> &'static str {
        match self {
            Choice::General => "general",
            Choice::AnimeVideo => "anime-video",
            Choice::Anime => "anime",
            Choice::Photo => "photo",
        }
    }

    pub fn from_id(id: &str) -> Option<Choice> {
        Choice::ALL.into_iter().find(|c| c.id() == id)
    }

    pub fn description(self) -> &'static str {
        match self {
            Choice::General => "Photos and real footage, fast. Adjustable denoise",
            Choice::AnimeVideo => "Animation, fastest",
            Choice::Anime => "Drawings and art, slow",
            Choice::Photo => "Photos, best quality, slowest",
        }
    }

    pub fn has_denoise(self) -> bool {
        self == Choice::General
    }

    /// The model files that run for an output scale of 2, 3 or 4. If their own
    /// scale differs, the result is resampled afterwards (requirement IO-3).
    pub fn model(self, scale: usize) -> &'static ModelInfo {
        let id = match self {
            Choice::General => "realesr-general-x4v3",
            Choice::AnimeVideo => match scale {
                2 => "realesr-animevideov3-x2",
                3 => "realesr-animevideov3-x3",
                _ => "realesr-animevideov3-x4",
            },
            Choice::Anime => "realesrgan-x4plus-anime",
            Choice::Photo => "realesrgan-x4plus",
        };
        find(id).expect("every choice names a bundled model")
    }

    /// Loads the model. `denoise` (0 keeps noise, 1 removes the most) applies
    /// only to the general model (requirement M-6).
    pub fn load(self, scale: usize, denoise: f32, device: Device, threads: usize) -> Result<Model> {
        let info = self.model(scale);
        if !self.has_denoise() {
            return info.load(device, threads);
        }
        if !(0.0..=1.0).contains(&denoise) {
            return Err(Error::Invalid("denoise is between 0 and 1".into()));
        }
        let weak = find("realesr-general-wdn-x4v3").expect("bundled");
        let weights: Cow<[u8]> = if denoise >= 1.0 {
            info.weights.into()
        } else {
            blend(info.weights, weak.weights, denoise).into()
        };
        Ok(Model::load(
            info.param, &weights, info.scale, device, threads,
        )?)
    }
}

/// `share × strong + (1 − share) × weak`, weight by weight, as upstream does.
///
/// Both files are the converter's: raw little-endian float32, with a zero flag
/// word before each convolution. Blending two zeros leaves zero, so every word
/// can be treated as a number.
fn blend(strong: &[u8], weak: &[u8], share: f32) -> Vec<u8> {
    assert_eq!(strong.len(), weak.len(), "the two models differ in shape");
    let float = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    strong
        .as_chunks::<4>()
        .0
        .iter()
        .zip(weak.as_chunks::<4>().0)
        .flat_map(|(s, w)| (share * float(s) + (1.0 - share) * float(w)).to_le_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_mixes_numbers_and_keeps_flags() {
        let pack = |v: [f32; 2]| -> Vec<u8> {
            let mut bytes = vec![0; 4];
            bytes.extend(v.iter().flat_map(|f| f.to_le_bytes()));
            bytes
        };
        let got = blend(&pack([1.0, -4.0]), &pack([3.0, 0.0]), 0.25);
        assert_eq!(got, pack([2.5, -1.0]));
    }

    #[test]
    fn every_choice_and_scale_has_a_model() {
        for choice in Choice::ALL {
            assert_eq!(Choice::from_id(choice.id()), Some(choice));
            for scale in 2..=4 {
                let native = choice.model(scale).scale;
                assert!(native == scale || native == 4);
            }
        }
        assert_eq!(Choice::default().model(4).id, MODELS[0].id);
    }
}
