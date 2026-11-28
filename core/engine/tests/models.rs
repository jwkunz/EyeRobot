//! Runs the real bundled models on the CPU, so it works in CI.
use eyerobot_engine::{bench, cpu_threads, models, tile, Device, Rgb};

fn run(id: &str, input: &Rgb, tile_side: usize) -> Rgb {
    let mut model = models::find(id)
        .unwrap()
        .load(Device::Cpu, cpu_threads())
        .unwrap();
    tile::enhance(&mut model, input, tile_side, |_, _| {}).unwrap()
}

/// Averages `scale`-sized blocks, undoing the upscale.
fn shrink(image: &Rgb, scale: usize) -> Rgb {
    let (w, h) = (image.width / scale, image.height / scale);
    let mut data = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let sum: u32 = (0..scale * scale)
                    .map(|i| {
                        let (sx, sy) = (x * scale + i % scale, y * scale + i / scale);
                        u32::from(image.data[(sy * image.width + sx) * 3 + c])
                    })
                    .sum();
                data.push((sum / (scale * scale) as u32) as u8);
            }
        }
    }
    Rgb {
        width: w,
        height: h,
        data,
    }
}

/// Every model loads, scales by the advertised factor and produces a picture
/// that resembles its input.
#[test]
fn every_model_upscales_a_picture() {
    let input = bench::sample(48);
    for info in &models::MODELS {
        let output = run(info.id, &input, 64);
        assert_eq!(
            (output.width, output.height),
            (48 * info.scale, 48 * info.scale),
            "{}",
            info.id
        );
        let likeness = bench::psnr(&shrink(&output, info.scale), &input).unwrap();
        assert!(
            likeness > 20.0,
            "{}: only {likeness:.1} dB like its input",
            info.id
        );
    }
}

#[test]
fn tiling_barely_changes_the_result() {
    let input = bench::sample(96);
    let whole = run("realesr-general-x4v3", &input, 96);
    let tiled = run("realesr-general-x4v3", &input, 40);
    let likeness = bench::psnr(&whole, &tiled).unwrap();
    assert!(likeness > 35.0, "tiled differs: {likeness:.1} dB");
}

#[test]
fn images_smaller_than_the_padding_work() {
    let input = bench::sample(3);
    let output = run("realesr-general-x4v3", &input, 128);
    assert_eq!((output.width, output.height), (12, 12));
}

/// The app calls from short-lived threads. On Android this crashed or hung
/// before all work moved to one thread; run these tests on a phone to prove it.
#[test]
fn works_from_one_new_thread_after_another() {
    let input = bench::sample(48);
    let first = run("realesr-general-x4v3", &input, 64);
    for _ in 0..3 {
        let again = std::thread::scope(|s| {
            s.spawn(|| run("realesr-general-x4v3", &input, 64))
                .join()
                .unwrap()
        });
        assert_eq!(again, first);
    }
}
