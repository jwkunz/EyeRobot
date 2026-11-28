//! The `eyerobot` command (requirements CLI-1 to CLI-3). A library so that the
//! desktop app can offer the same command.
use std::{
    ffi::OsString,
    fs,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

use clap::{Parser, Subcommand};
use eyerobot_engine::{
    cpu_threads,
    device::{Preference, State},
    encode::Format,
    gpu_memory_mib, gpus,
    job::{self, Event, Settings, NAME_MARK},
    models::{Choice, DEFAULT_DENOISE},
    Error,
};

#[derive(Parser)]
#[command(
    name = "eyerobot",
    bin_name = "eyerobot",
    version,
    about = "Enhance pictures on this computer with Real-ESRGAN"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Enhance pictures. Originals are never changed.
    Enhance(Enhance),
    /// List the models.
    Models,
    /// List the processors that can do the work.
    Devices,
}

#[derive(clap::Args)]
struct Enhance {
    /// PNG, JPEG or WebP files, or folders of them.
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    /// Folder for the results [default: beside each input].
    #[arg(short, long, value_name = "FOLDER")]
    output: Option<PathBuf>,
    /// general, anime-video, anime or photo.
    #[arg(short, long, default_value = "general", value_parser = choice)]
    model: Choice,
    /// How many times larger: 2, 3 or 4.
    #[arg(short, long, default_value_t = 4)]
    scale: usize,
    /// For the general model: 0 keeps noise, 1 removes the most.
    #[arg(short, long, default_value_t = DEFAULT_DENOISE)]
    denoise: f32,
    /// png, jpg or webp [default: the input's format].
    #[arg(short, long, value_parser = format)]
    format: Option<Format>,
    /// 1 to 100, for jpg and webp [default: jpg 92, webp 90].
    #[arg(short, long)]
    quality: Option<u8>,
    /// auto, gpu or cpu.
    #[arg(long, default_value = "auto", value_parser = preference)]
    device: Preference,
    /// Tile side in pixels, 32 to 512 [default: by free memory].
    #[arg(long)]
    tile: Option<usize>,
}

fn choice(text: &str) -> Result<Choice, String> {
    Choice::from_id(text).ok_or_else(|| "choose general, anime-video, anime or photo".into())
}

fn format(text: &str) -> Result<Format, String> {
    Format::from_extension(text).ok_or_else(|| "choose png, jpg or webp".into())
}

fn preference(text: &str) -> Result<Preference, String> {
    Preference::from_id(text).ok_or_else(|| "choose auto, gpu or cpu".into())
}

/// Words that, as the first argument, mean the command line is wanted.
pub fn is_command(argument: &str) -> bool {
    matches!(
        argument,
        "enhance" | "models" | "devices" | "help" | "--help" | "-h" | "--version" | "-V"
    )
}

/// Runs the command and returns the exit code: 0 for success, 1 if anything
/// failed, 2 for a mistake in the arguments, 130 if interrupted.
pub fn run(args: impl IntoIterator<Item = OsString>) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return error.exit_code();
        }
    };
    match cli.command {
        Command::Models => {
            for choice in Choice::ALL {
                println!("{:<12} {}", choice.id(), choice.description());
            }
            0
        }
        Command::Devices => {
            println!("cpu    {} threads", cpu_threads());
            let found = gpus();
            for gpu in &found {
                let memory = gpu_memory_mib(gpu.index).unwrap_or(0);
                println!("gpu    {} ({memory} MB free)", gpu.name);
            }
            if found.is_empty() {
                println!("gpu    none usable");
            }
            0
        }
        Command::Enhance(options) => enhance(options),
    }
}

/// Where device choices are remembered between runs.
fn state_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
        .map(|base| base.join("eyerobot"))
}

/// Replaces folders by the pictures directly inside them, in name order. Earlier
/// results found there are skipped, so a folder can be run again.
fn expand(inputs: &[PathBuf]) -> (Vec<PathBuf>, bool) {
    let mut files = Vec::new();
    let mut complete = true;
    for input in inputs {
        if !input.is_dir() {
            files.push(input.clone());
            continue;
        }
        let entries = match fs::read_dir(input) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("{}: {error}", input.display());
                complete = false;
                continue;
            }
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && Format::from_path(p).is_some() && !is_result(p))
            .collect();
        found.sort();
        if found.is_empty() {
            eprintln!("{}: no pictures to enhance", input.display());
        }
        files.extend(found);
    }
    (files, complete)
}

fn is_result(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().contains(NAME_MARK))
}

fn duration(seconds: f64) -> String {
    let s = seconds.round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}

fn enhance(options: Enhance) -> i32 {
    let settings = Settings {
        choice: options.model,
        scale: options.scale,
        denoise: options.denoise,
        format: options.format,
        quality: options.quality,
        device: options.device,
        tile: options.tile,
        out_dir: options.output,
        preview: None,
        edits: Default::default(),
        max_result_pixels: None,
    };
    if let Err(error) = settings.check() {
        eprintln!("{error}");
        return 2;
    }

    // Ctrl-C finishes the current tile and removes the unfinished file.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    // Fails only if a handler exists already; Ctrl-C then simply ends the program.
    let _ = ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed));

    let mut state = state_dir().map_or_else(State::in_memory, |dir| State::open(&dir));
    let (files, complete) = expand(&options.inputs);
    let live = std::io::stderr().is_terminal();
    let mut failures = usize::from(!complete);

    for (number, file) in files.iter().enumerate() {
        eprintln!("[{}/{}] {}", number + 1, files.len(), file.display());
        let mut started = Instant::now();
        let mut showing = false;
        let result = job::enhance_file(file, &settings, &mut state, &cancel, &mut |event| {
            if showing && !matches!(event, Event::Progress { .. }) {
                eprintln!();
                showing = false;
            }
            match event {
                Event::Warning(text) => eprintln!("  note: {text}"),
                Event::Starting { device, tile } => {
                    eprintln!("  on {device}, tile {tile}");
                    started = Instant::now();
                }
                Event::Progress { done, total } if live => {
                    let spent = started.elapsed().as_secs_f64();
                    let left = spent / done as f64 * (total - done) as f64;
                    eprint!(
                        "\r  {:3}%  about {} left      ",
                        done * 100 / total,
                        duration(left)
                    );
                    let _ = std::io::stderr().flush();
                    showing = true;
                }
                Event::Progress { .. } => {}
            }
        });
        if showing {
            eprintln!();
        }
        match result {
            Ok(outcome) => println!(
                "{}  {}×{}, {} on {}",
                outcome.output.display(),
                outcome.width,
                outcome.height,
                duration(outcome.seconds),
                outcome.device
            ),
            Err(Error::Cancelled) => {
                eprintln!("cancelled");
                return 130;
            }
            // One failure does not stop the rest (requirement F-2).
            Err(error) => {
                eprintln!("  failed: {error}");
                failures += 1;
            }
        }
    }
    if failures > 0 {
        eprintln!("{failures} failed");
    }
    i32::from(failures > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_arguments_are_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn folders_expand_to_pictures_but_not_earlier_results() {
        let dir = std::env::temp_dir().join(format!("eyerobot-expand-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub.png")).unwrap();
        for name in ["b.JPG", "a.png", "a-eyerobot-4x.png", "notes.txt"] {
            fs::write(dir.join(name), b"").unwrap();
        }
        let (files, complete) = expand(std::slice::from_ref(&dir));
        fs::remove_dir_all(&dir).unwrap();
        assert!(complete);
        assert_eq!(files, [dir.join("a.png"), dir.join("b.JPG")]);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(4.4), "4 s");
        assert_eq!(duration(75.0), "1 min 15 s");
        assert_eq!(duration(7380.0), "2 h 03 min");
    }
}
