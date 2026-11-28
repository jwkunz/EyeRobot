//! Choosing between the CPU and the GPU, and choosing a tile size
//! (requirements E-1 to E-4 and E-8).
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::{
    bench, cpu_threads, gpu_memory_mib, gpus, models::ModelInfo, tile, Device, Gpu, Result,
};

/// The user's device setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Preference {
    #[default]
    Auto,
    Gpu,
    Cpu,
}

impl Preference {
    pub fn from_id(id: &str) -> Option<Preference> {
        match id {
            "auto" => Some(Preference::Auto),
            "gpu" => Some(Preference::Gpu),
            "cpu" => Some(Preference::Cpu),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// GPUs whose driver took the program down.
    #[serde(default)]
    disabled_gpus: BTreeSet<String>,
    /// "model|gpu|version" to "cpu" or "gpu".
    #[serde(default)]
    fastest: BTreeMap<String, String>,
}

/// What is remembered between runs, in a folder the caller provides.
#[derive(Debug, Default)]
pub struct State {
    dir: Option<PathBuf>,
    saved: Saved,
}

const FILE: &str = "devices.json";
const MARKER: &str = "gpu-run-";

impl State {
    /// Remembers nothing.
    pub fn in_memory() -> State {
        State::default()
    }

    /// Reads the state in `dir`, and notes any GPU run that never finished.
    /// Problems with the folder are not fatal: choices are then made afresh.
    pub fn open(dir: &Path) -> State {
        let saved = fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut state = State {
            dir: Some(dir.to_owned()),
            saved,
        };
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pid) = name.strip_prefix(MARKER) else {
                continue;
            };
            // Another copy of EyeRobot may be using the GPU right now.
            if pid != std::process::id().to_string() && Path::new("/proc").join(pid).exists() {
                continue;
            }
            if let Ok(gpu) = fs::read_to_string(entry.path()) {
                state.saved.disabled_gpus.insert(gpu);
            }
            let _ = fs::remove_file(entry.path());
            state.save();
        }
        state
    }

    pub fn is_disabled(&self, gpu: &str) -> bool {
        self.saved.disabled_gpus.contains(gpu)
    }

    fn save(&self) {
        if let Some(dir) = &self.dir {
            if let Ok(bytes) = serde_json::to_vec_pretty(&self.saved) {
                let _ = fs::create_dir_all(dir);
                let _ = fs::write(dir.join(FILE), bytes);
            }
        }
    }

    /// Marks that the GPU is in use until the guard is dropped. If the program
    /// dies meanwhile, the marker stays and [`State::open`] finds it.
    pub fn guard(&self, device: Device) -> Guard {
        let marker = match (device, &self.dir) {
            (Device::Gpu(index), Some(dir)) => gpus()
                .into_iter()
                .find(|g| g.index == index)
                .and_then(|gpu| {
                    let path = dir.join(format!("{MARKER}{}", std::process::id()));
                    fs::create_dir_all(dir).ok()?;
                    fs::write(&path, gpu.name).ok()?;
                    Some(path)
                }),
            _ => None,
        };
        Guard(marker)
    }
}

#[must_use]
pub struct Guard(Option<PathBuf>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

pub struct Chosen {
    pub device: Device,
    /// "CPU" or the GPU's name.
    pub name: String,
    /// Something the user should be told.
    pub warning: Option<String>,
}

fn on_cpu(warning: Option<String>) -> Chosen {
    Chosen {
        device: Device::Cpu,
        name: "CPU".into(),
        warning,
    }
}

fn on_gpu(gpu: Gpu, warning: Option<String>) -> Chosen {
    Chosen {
        device: Device::Gpu(gpu.index),
        name: gpu.name,
        warning,
    }
}

/// Picks the device for one model.
pub fn choose(state: &mut State, preference: Preference, model: &ModelInfo) -> Chosen {
    if preference == Preference::Cpu {
        return on_cpu(None);
    }
    let mut found = gpus();
    found.sort_by_key(|g| !g.is_default);
    let Some(gpu) = found.into_iter().next() else {
        return on_cpu(Some(
            "no usable GPU was found, so the CPU is used; this may be much slower".into(),
        ));
    };

    if state.is_disabled(&gpu.name) {
        if preference == Preference::Auto {
            return on_cpu(Some(format!(
                "the CPU is used because a run on {} did not finish last time; \
                 choose the GPU to try it again",
                gpu.name
            )));
        }
        // Asking for the GPU by name is permission to try again.
        state.saved.disabled_gpus.remove(&gpu.name);
        state.save();
        let warning = format!("trying {} again", gpu.name);
        return on_gpu(gpu, Some(warning));
    }
    if preference == Preference::Gpu {
        return on_gpu(gpu, None);
    }

    let key = format!("{}|{}|{}", model.id, gpu.name, env!("CARGO_PKG_VERSION"));
    let fastest = match state.saved.fastest.get(&key) {
        Some(known) => known.clone(),
        None => {
            // Time one small tile on each. A GPU that fails here loses.
            let cpu = time_tile(state, model, Device::Cpu);
            let accelerated = time_tile(state, model, Device::Gpu(gpu.index));
            let winner = match (cpu, accelerated) {
                (Ok(c), Ok(g)) if g < c => "gpu",
                (Err(_), Ok(_)) => "gpu",
                _ => "cpu",
            };
            state.saved.fastest.insert(key, winner.to_owned());
            state.save();
            winner.to_owned()
        }
    };
    if fastest == "gpu" {
        on_gpu(gpu, None)
    } else {
        on_cpu(None)
    }
}

/// Seconds for one tile, after a first run that warms the device up.
fn time_tile(state: &State, model: &ModelInfo, device: Device) -> Result<f64> {
    const SIDE: usize = 64;
    let _guard = state.guard(device);
    let mut loaded = model.load(device, cpu_threads())?;
    let input = bench::sample(SIDE);
    let cancel = AtomicBool::new(false);
    let mut seconds = 0.0;
    for _ in 0..2 {
        let started = Instant::now();
        let mut ignore = |_, _| {};
        let mut upscaled = tile::Upscaled::new(&mut loaded, &input, SIDE, &cancel, &mut ignore)?;
        crate::rows::collect(&mut upscaled)?;
        seconds = started.elapsed().as_secs_f64();
    }
    Ok(seconds)
}

/// The smallest tile worth trying.
pub const MIN_TILE: usize = 32;

/// The largest tile that should fit, given the memory that is free.
pub fn auto_tile(device: Device, model: &ModelInfo) -> usize {
    match device {
        // Tiles stay modest: a long single GPU job can trip the driver's
        // watchdog on slow hardware.
        Device::Gpu(index) => match gpu_memory_mib(index).unwrap_or(0) {
            1000.. => 128,
            400.. => 100,
            190.. => 64,
            _ => MIN_TILE,
        },
        // The large models need about 1.7 GB at 128.
        Device::Cpu => match (model.slow, free_memory_mib()) {
            (true, Some(free)) if free < 1000 => MIN_TILE,
            (true, Some(free)) if free < 2500 => 64,
            (false, Some(free)) if free < 500 => 64,
            _ => 128,
        },
    }
}

/// Memory the system could still hand out.
pub fn free_memory_mib() -> Option<u64> {
    let info = fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|l| l.starts_with("MemAvailable:"))?;
    line.split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()
        .map(|kib| kib / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unfinished_gpu_run_disables_that_gpu() {
        let dir = tempfile::tempdir().unwrap();
        // No process has this number, as if it died mid-run.
        fs::write(dir.path().join(format!("{MARKER}999999999")), "Some GPU").unwrap();
        assert!(State::open(dir.path()).is_disabled("Some GPU"));
        // And it stays remembered once the marker is gone.
        assert!(State::open(dir.path()).is_disabled("Some GPU"));
    }

    #[test]
    fn a_marker_of_a_running_process_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join(format!("{MARKER}1"));
        fs::write(&marker, "Busy GPU").unwrap();
        assert!(!State::open(dir.path()).is_disabled("Busy GPU"));
        assert!(marker.exists());
    }

    #[test]
    fn a_damaged_state_file_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), "not json").unwrap();
        assert!(!State::open(dir.path()).is_disabled("Some GPU"));
    }
}
