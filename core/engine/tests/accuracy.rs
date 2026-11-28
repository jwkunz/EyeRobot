//! The engine's pictures against two independent references (requirement E-6):
//! upstream's own program, and PyTorch for the converted models. The pictures in
//! `tests/data` come from `scripts/make_references.py`.
use std::{path::PathBuf, sync::atomic::AtomicBool};

use eyerobot_engine::{
    bench,
    device::State,
    job::{self, Settings},
    models::Choice,
    Rgb,
};

/// The requirement, in dB. Phones compute in half precision, which is 2.5 times
/// faster and rounds a little differently.
const REQUIRED: f64 = if cfg!(target_arch = "aarch64") {
    40.0
} else {
    50.0
};

/// `EYEROBOT_TEST_DATA` points elsewhere when the test runs on a phone.
fn data(name: &str) -> PathBuf {
    std::env::var_os("EYEROBOT_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data"))
        .join(name)
}

fn open(path: &std::path::Path) -> Rgb {
    let image = image::open(path).unwrap().into_rgb8();
    Rgb {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_raw(),
    }
}

/// Runs a whole job, file to file, as the command does, and compares.
fn check(reference: &str, choice: Choice, scale: usize, denoise: f32, tile: usize) {
    let out = tempfile::tempdir().unwrap();
    let settings = Settings {
        choice,
        scale,
        denoise,
        tile: Some(tile),
        device: eyerobot_engine::device::Preference::Cpu,
        out_dir: Some(out.path().to_owned()),
        ..Settings::default()
    };
    let outcome = job::enhance_file(
        &data("input.png"),
        &settings,
        &mut State::in_memory(),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    let likeness = bench::psnr(&open(&outcome.output), &open(&data(reference))).unwrap();
    println!("{reference}: {likeness:.1} dB");
    assert!(
        likeness >= REQUIRED,
        "{reference}: {likeness:.1} dB, below {REQUIRED}"
    );
}

#[test]
fn matches_upstream() {
    for scale in 2..=4 {
        check(
            &format!("upstream-realesr-animevideov3-x{scale}.png"),
            Choice::AnimeVideo,
            scale,
            1.0,
            32,
        );
    }
    check(
        "upstream-realesrgan-x4plus-anime.png",
        Choice::Anime,
        4,
        1.0,
        32,
    );
    check("upstream-realesrgan-x4plus.png", Choice::Photo, 4, 1.0, 32);
}

/// One tile, as the PyTorch references were computed over the whole picture.
#[test]
fn converted_models_match_pytorch() {
    check("pytorch-general.png", Choice::General, 4, 1.0, 64);
    check("pytorch-general-denoise50.png", Choice::General, 4, 0.5, 64);
    check("pytorch-general-wdn.png", Choice::General, 4, 0.0, 64);
}
