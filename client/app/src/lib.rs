//! The Tauri shell. M0 scope: report the device and time the bundled models.
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};

use base64::Engine as _;
use eyerobot_engine::{bench, cpu_threads, gpus, models, Device, Rgb};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Bench {
    /// Held for the length of a run: one job at a time. Keeps the CPU picture
    /// of each model, to compare the GPU's with.
    cpu_outputs: Mutex<HashMap<String, Rgb>>,
}

#[derive(Serialize)]
struct SystemInfo {
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    cpu_threads: usize,
    gpus: Vec<String>,
    crashed: Option<String>,
}

#[derive(Serialize)]
struct BenchResult {
    load_seconds: f64,
    run_seconds: f64,
    megapixels_per_second: f64,
    gpu_vs_cpu_db: Option<f64>,
    before: String,
    after: String,
}

/// Exists only while a GPU run is in progress. Finding it at start-up means the
/// driver took the app down with it (requirement E-4).
fn marker(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("gpu-run"))
}

fn data_url(image: &Rgb) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, image.width as u32, image.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&image.data))
        .map_err(|e| e.to_string())?;
    let text = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/png;base64,{text}"))
}

#[tauri::command(async)]
fn system_info(app: AppHandle) -> SystemInfo {
    let crashed = marker(&app).ok().and_then(|path| {
        let model = fs::read_to_string(&path).ok()?;
        let _ = fs::remove_file(path);
        Some(model)
    });
    SystemInfo {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        cpu_threads: cpu_threads(),
        gpus: gpus().into_iter().map(|g| g.name).collect(),
        crashed,
    }
}

fn measure(app: &AppHandle, model: &str, device: &str) -> Result<BenchResult, String> {
    let info = models::find(model).ok_or_else(|| format!("unknown model {model}"))?;
    let target = match device {
        "cpu" => Device::Cpu,
        "gpu" => {
            let found = gpus();
            let gpu = found.iter().find(|g| g.is_default).or(found.first());
            Device::Gpu(gpu.ok_or("no usable GPU")?.index)
        }
        other => return Err(format!("unknown device {other}")),
    };

    let state: State<Bench> = app.state();
    let mut cpu_outputs = state
        .cpu_outputs
        .try_lock()
        .map_err(|_| "another test is running")?;

    let marker = marker(app)?;
    if target != Device::Cpu {
        fs::write(&marker, model).map_err(|e| e.to_string())?;
    }
    let report = bench::run(info, target, cpu_threads(), |done, total| {
        let _ = app.emit("bench-progress", (done, total));
    });
    if target != Device::Cpu {
        let _ = fs::remove_file(&marker);
    }
    let report = report.map_err(|e| e.to_string())?;

    let result = BenchResult {
        load_seconds: report.load_seconds,
        run_seconds: report.run_seconds,
        megapixels_per_second: report.megapixels_per_second(),
        gpu_vs_cpu_db: match target {
            Device::Cpu => None,
            Device::Gpu(_) => cpu_outputs
                .get(model)
                .and_then(|cpu| bench::psnr(cpu, &report.output)),
        },
        before: data_url(&bench::sample(bench::SIDE))?,
        after: data_url(&report.output)?,
    };
    if target == Device::Cpu {
        cpu_outputs.insert(model.to_owned(), report.output);
    }
    Ok(result)
}

#[tauri::command]
async fn benchmark(app: AppHandle, model: String, device: String) -> Result<BenchResult, String> {
    tauri::async_runtime::spawn_blocking(move || measure(&app, &model, &device))
        .await
        .map_err(|e| e.to_string())?
}

/// Runs the default model on the CPU and, if there is one, the GPU, without
/// opening a window. Checks that a packaged build works. Returns false if a run
/// fails or the GPU's picture differs from the CPU's.
pub fn self_test() -> bool {
    let model = &models::MODELS[0];
    let mut devices = vec![("cpu".to_owned(), Device::Cpu)];
    let found = gpus();
    match found.iter().find(|g| g.is_default).or(found.first()) {
        Some(gpu) => devices.push((gpu.name.clone(), Device::Gpu(gpu.index))),
        None => println!("no usable GPU; testing the CPU only"),
    }

    let mut reference: Option<Rgb> = None;
    for (name, device) in devices {
        let report = match bench::run(model, device, cpu_threads(), |_, _| {}) {
            Ok(report) => report,
            Err(error) => {
                println!("{} on {name}: FAILED: {error}", model.id);
                return false;
            }
        };
        print!("{} on {name}: {:.2} s", model.id, report.run_seconds);
        match &reference {
            None => {
                println!();
                reference = Some(report.output);
            }
            Some(cpu) => {
                let likeness = bench::psnr(cpu, &report.output).unwrap_or(0.0);
                println!(", match with the CPU {likeness:.0} dB");
                if likeness < 35.0 {
                    println!("FAILED: the GPU computes a different picture");
                    return false;
                }
            }
        }
    }
    println!("self-test passed");
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Bench::default())
        .invoke_handler(tauri::generate_handler![system_info, benchmark])
        .run(tauri::generate_context!())
        .expect("EyeRobot could not start");
}
