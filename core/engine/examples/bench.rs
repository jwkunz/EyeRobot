//! Times one model and prints each tile as it finishes, for finding performance
//! problems. Runs on the desktop, or on a phone through `adb shell`.
//!
//!     bench MODEL cpu|gpu THREADS [TILE] [SIDE]
use std::time::Instant;

use eyerobot_engine::{bench, cpu_threads, gpus, models, tile, Device};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [id, device, threads, rest @ ..] = args.as_slice() else {
        eprintln!("usage: bench MODEL cpu|gpu THREADS [TILE] [SIDE]   (THREADS 0 = default)");
        for model in &models::MODELS {
            eprintln!("  {}", model.id);
        }
        std::process::exit(2);
    };
    let model = models::find(id).ok_or("unknown model")?;
    let device = match device.as_str() {
        "cpu" => Device::Cpu,
        "gpu" => Device::Gpu(gpus().first().ok_or("no usable GPU")?.index),
        _ => return Err("the device is cpu or gpu".into()),
    };
    let threads = match threads.parse()? {
        0 => cpu_threads(),
        n => n,
    };
    let tile_side = rest.first().map_or(Ok(bench::TILE), |s| s.parse())?;
    let side = rest.get(1).map_or(Ok(bench::SIDE), |s| s.parse())?;

    println!(
        "{id} {device:?} threads={threads} (default {}) tile={tile_side} input={side}",
        cpu_threads()
    );
    // REPEAT=n runs n times. NEW_THREAD=1 gives each its own short-lived thread,
    // and PAUSE_MS waits in between.
    let var = |name: &str| std::env::var(name).ok().and_then(|v| v.parse().ok());
    let repeat: u64 = var("REPEAT").unwrap_or(1);
    let pause = std::time::Duration::from_millis(var("PAUSE_MS").unwrap_or(0));
    let new_thread = var("NEW_THREAD") == Some(1u64);
    let once = || -> Result<(), eyerobot_engine::Error> {
        let started = Instant::now();
        let mut loaded = model.load(device, threads)?;
        println!("loaded in {:.2} s", started.elapsed().as_secs_f64());
        let started = Instant::now();
        tile::enhance(
            &mut loaded,
            &bench::sample(side),
            tile_side,
            |done, total| {
                println!(
                    "tile {done}/{total} at {:.2} s",
                    started.elapsed().as_secs_f64()
                );
            },
        )?;
        println!("run {:.2} s", started.elapsed().as_secs_f64());
        Ok(())
    };
    for _ in 0..repeat {
        if new_thread {
            std::thread::scope(|s| s.spawn(once).join().expect("the run panicked"))?;
        } else {
            once()?;
        }
        std::thread::sleep(pause);
    }
    Ok(())
}
