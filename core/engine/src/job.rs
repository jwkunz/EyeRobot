//! From an input file to a finished output file.
use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};

use crate::{
    cpu_threads,
    decode::{self, Picture},
    device::{self, Preference, State},
    edit::{self, Edits},
    encode::{self, Extras, Format},
    metadata,
    models::{Choice, DEFAULT_DENOISE},
    rows::{Buffer, OnWhite, Resize, Rows, Tap, Thumbnail, WithAlpha},
    tile::{self, Upscaled},
    Device, Error, Result,
};

#[derive(Debug, Clone)]
pub struct Settings {
    pub choice: Choice,
    /// 2, 3 or 4.
    pub scale: usize,
    /// Only used by [`Choice::General`].
    pub denoise: f32,
    /// `None` keeps the input's format.
    pub format: Option<Format>,
    /// 1 to 100 for JPEG and WebP; `None` for the format's default.
    pub quality: Option<u8>,
    pub device: Preference,
    /// `None` chooses by free memory.
    pub tile: Option<usize>,
    /// `None` writes next to the input.
    pub out_dir: Option<PathBuf>,
    /// Also return a copy of the result no longer than this on either side.
    pub preview: Option<usize>,
    /// Adjustments made to the picture before it is enhanced.
    pub edits: Edits,
    /// Refuse jobs whose result would have more pixels than this.
    pub max_result_pixels: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            choice: Choice::default(),
            scale: 4,
            denoise: DEFAULT_DENOISE,
            format: None,
            quality: None,
            device: Preference::Auto,
            tile: None,
            out_dir: None,
            preview: None,
            edits: Edits::default(),
            max_result_pixels: None,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        let invalid = |why: &str| Err(Error::Invalid(why.into()));
        if !(2..=4).contains(&self.scale) {
            return invalid("the scale is 2, 3 or 4");
        }
        if !(0.0..=1.0).contains(&self.denoise) {
            return invalid("denoise is between 0 and 1");
        }
        if self.quality.is_some_and(|q| !(1..=100).contains(&q)) {
            return invalid("quality is between 1 and 100");
        }
        if self
            .tile
            .is_some_and(|t| !(device::MIN_TILE..=512).contains(&t))
        {
            return invalid("the tile size is between 32 and 512");
        }
        self.edits.check()
    }
}

/// News about a job while it runs.
#[derive(Debug)]
pub enum Event<'a> {
    Warning(&'a str),
    /// Processing begins, or begins again with different settings.
    Starting {
        device: &'a str,
        tile: usize,
    },
    /// Tiles finished out of all tiles.
    Progress {
        done: usize,
        total: usize,
    },
}

#[derive(Debug)]
pub struct Outcome {
    pub output: PathBuf,
    pub width: usize,
    pub height: usize,
    pub device: String,
    pub seconds: f64,
    /// Present if [`Settings::preview`] asked for it.
    pub preview: Option<Thumbnail>,
}

/// Why `format` cannot hold a `width` × `height` result, if it cannot.
pub fn format_problem(format: Format, width: usize, height: usize) -> Option<String> {
    let name = format.extension().to_uppercase();
    if width.max(height) > format.max_side() {
        return Some(format!(
            "{width}×{height} is more than {name} can hold ({} pixels per side)",
            format.max_side()
        ));
    }
    // WebP is built in memory: the picture, the encoder's own copy and room to
    // spare come to about 8 bytes per pixel.
    if format == Format::Webp {
        let needed = (width as u64 * height as u64 * 8) >> 20;
        if device::free_memory_mib().is_some_and(|free| needed > free) {
            return Some(format!(
                "saving {width}×{height} as WebP needs about {needed} MB of free memory"
            ));
        }
    }
    None
}

/// Enhances one picture. The original is never touched, and no output file
/// appears unless the whole job succeeds.
pub fn enhance_file(
    input: &Path,
    settings: &Settings,
    state: &mut State,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Event),
) -> Result<Outcome> {
    settings.check()?;
    let started = Instant::now();
    let picture = prepare(input, &settings.edits)?;
    enhance_picture(picture, input, settings, state, cancel, report, started)
}

/// Reads a picture and applies the edits that come before enhancing.
fn prepare(input: &Path, edits: &Edits) -> Result<Picture> {
    let mut picture = decode::load(input)?;
    if !edits.is_none() {
        picture.edit(edits)?;
    }
    Ok(picture)
}

/// The side, in pixels of the input, of the square that [`sample`] enhances.
pub const SAMPLE_SIDE: usize = 256;

/// How much of a `width` × `height` picture a sample covers.
pub fn sample_size(width: usize, height: usize) -> (usize, usize) {
    (width.min(SAMPLE_SIDE), height.min(SAMPLE_SIDE))
}

/// A part of a picture, as it was and enhanced.
#[derive(Debug)]
pub struct Sample {
    pub before: Thumbnail,
    pub outcome: Outcome,
}

/// Enhances only a small part of a picture, around the point `centre` (as
/// fractions of the width and height after the edits), so that settings can be
/// judged quickly (requirement F-3). Set [`Settings::preview`] to get the
/// enhanced pixels back.
pub fn sample(
    input: &Path,
    settings: &Settings,
    centre: (f32, f32),
    state: &mut State,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Event),
) -> Result<Sample> {
    settings.check()?;
    let started = Instant::now();
    let mut picture = prepare(input, &settings.edits)?;
    let (full_w, full_h) = (picture.rgb.width, picture.rgb.height);
    let (width, height) = sample_size(full_w, full_h);
    // Centred on the point, but never reaching outside the picture.
    let start = |at: f32, size: usize, full: usize| {
        let middle = (at.clamp(0.0, 1.0) * full as f32).round() as usize;
        middle.saturating_sub(size / 2).min(full - size)
    };
    picture.cut(
        start(centre.0, width, full_w),
        start(centre.1, height, full_h),
        width,
        height,
    );
    let before = picture.thumbnail(SAMPLE_SIDE)?;
    let outcome = enhance_picture(picture, input, settings, state, cancel, report, started)?;
    Ok(Sample { before, outcome })
}

/// Everything after reading: enhances `picture`, whose name and place `input`
/// gives to the result.
fn enhance_picture(
    picture: Picture,
    input: &Path,
    settings: &Settings,
    state: &mut State,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Event),
    started: Instant,
) -> Result<Outcome> {
    let scale = settings.scale;
    let (width, height) = (picture.rgb.width * scale, picture.rgb.height * scale);

    let pixels = width as u64 * height as u64;
    if let Some(limit) = settings.max_result_pixels {
        if pixels > limit {
            return Err(Error::TooLarge(format!(
                "the result would be {} megapixels and the limit is {}; \
                 choose a smaller size, crop, or decimate first",
                pixels / 1_000_000,
                limit / 1_000_000
            )));
        }
    }

    // Settle the format before any slow work (requirement IO-8).
    let mut format = settings.format.unwrap_or(picture.format);
    if let Some(problem) = format_problem(format, width, height) {
        if settings.format.is_some() || format == Format::Png {
            return Err(Error::TooLarge(format!(
                "{problem}; save it as PNG instead"
            )));
        }
        report(Event::Warning(&format!("{problem}; saving as PNG instead")));
        format = Format::Png;
    }
    if picture.alpha.is_some() && !format.has_transparency() {
        report(Event::Warning(
            "JPEG has no transparency, so the picture is laid over white",
        ));
    }
    let quality = settings
        .quality
        .unwrap_or_else(|| encode::default_quality(format));
    let exif = picture
        .exif
        .as_deref()
        .and_then(|raw| metadata::clean_exif(raw, width as u32, height as u32));
    let icc = picture.icc.clone().and_then(metadata::rgb_profile);

    let out_dir = match &settings.out_dir {
        Some(dir) => dir.clone(),
        None => input
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_owned(),
    };
    fs::create_dir_all(&out_dir)
        .map_err(|e| Error::Write(format!("{}: {e}", out_dir.display())))?;

    let model_info = settings.choice.model(scale);
    let chosen = device::choose(state, settings.device, model_info);
    if let Some(warning) = &chosen.warning {
        report(Event::Warning(warning));
    }
    let (mut device, mut device_name) = (chosen.device, chosen.name);
    let mut side = settings
        .tile
        .unwrap_or_else(|| device::auto_tile(device, model_info));

    let mut preview = Thumbnail::default();
    let temporary = loop {
        report(Event::Starting {
            device: &device_name,
            tile: side,
        });
        let mut attempt = || -> Result<tempfile::NamedTempFile> {
            let _guard = state.guard(device);
            let mut model = settings
                .choice
                .load(scale, settings.denoise, device, cpu_threads())?;
            let mut file = unfinished_file(&out_dir)?;

            let mut progress = |done, total| report(Event::Progress { done, total });
            let upscaled = Upscaled::new(&mut model, &picture.rgb, side, cancel, &mut progress)?;
            // Models without the asked-for scale are resampled (IO-3).
            let colour: Box<dyn Rows + '_> = if upscaled.width() == width {
                Box::new(upscaled)
            } else {
                Box::new(Resize::new(upscaled, width, height))
            };
            let mut rows: Box<dyn Rows + '_> = match &picture.alpha {
                None => colour,
                Some(alpha) => {
                    let plane =
                        Buffer::new(picture.rgb.width, picture.rgb.height, 1, alpha.clone());
                    let joined = WithAlpha::new(colour, Resize::new(plane, width, height));
                    if format.has_transparency() {
                        Box::new(joined)
                    } else {
                        Box::new(OnWhite::new(joined))
                    }
                }
            };
            if let Some(limit) = settings.preview {
                rows = Box::new(Tap::new(rows, limit, &mut preview));
            }
            let extras = Extras {
                exif: exif.as_deref(),
                icc: icc.as_deref(),
            };
            encode::write(&mut *rows, format, quality, extras, file.as_file_mut())?;
            Ok(file)
        };
        match attempt() {
            Ok(file) => break file,
            // Most often the device ran out of memory (requirement E-3).
            Err(Error::Model(error)) if side > device::MIN_TILE => {
                side = (side / 2).max(device::MIN_TILE);
                report(Event::Warning(&format!("{error}; trying smaller tiles")));
            }
            Err(Error::Model(error))
                if device != Device::Cpu && settings.device == Preference::Auto =>
            {
                report(Event::Warning(&format!(
                    "{error} on {device_name}; using the CPU"
                )));
                device = Device::Cpu;
                device_name = "CPU".into();
                side = settings
                    .tile
                    .unwrap_or_else(|| device::auto_tile(device, model_info));
            }
            Err(error) => return Err(error),
        }
    };

    let output = save_as_new(temporary, input, &out_dir, &format!("{scale}x"), format)?;
    Ok(Outcome {
        output,
        width,
        height,
        device: device_name,
        seconds: started.elapsed().as_secs_f64(),
        preview: settings.preview.map(|_| preview),
    })
}

/// Where a result is written until it is complete.
fn unfinished_file(out_dir: &Path) -> Result<tempfile::NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".eyerobot-")
        .suffix(".part")
        // Ordinary file permissions, as the user's umask allows.
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(out_dir)
        .map_err(|e| Error::Write(format!("{}: {e}", out_dir.display())))
}

/// Shrinks a result this engine saved as PNG by a whole `factor`, filtering first
/// so that detail is averaged away instead of aliasing ("decimation"). It works
/// row by row, so even a result too large to enhance again can be shrunk.
pub fn shrink_file(
    input: &Path,
    factor: usize,
    out_dir: &Path,
    preview: Option<usize>,
) -> Result<Outcome> {
    let started = Instant::now();
    let saved = encode::reopen(input)?;
    let (from_w, from_h) = (saved.rows.width(), saved.rows.height());
    if factor < 2 || from_w.min(from_h) < factor {
        return Err(Error::Invalid(format!(
            "a {from_w}×{from_h} picture cannot be shrunk by {factor}"
        )));
    }
    let (width, height) = (from_w / factor, from_h / factor);
    let resized = Box::new(Resize::new(saved.rows, width, height));
    let change = format!("1-{factor}");
    finish(
        input,
        resized,
        Carried {
            exif: saved.exif,
            icc: saved.icc,
        },
        out_dir,
        &change,
        preview,
        started,
    )
}

/// The metadata a saved result passes on to the next.
struct Carried {
    exif: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
}

/// Writes rows worked out from an earlier result to a new PNG.
fn finish(
    input: &Path,
    source: Box<dyn Rows + '_>,
    carried: Carried,
    out_dir: &Path,
    change: &str,
    preview: Option<usize>,
    started: Instant,
) -> Result<Outcome> {
    let (width, height) = (source.width(), source.height());
    let exif = carried
        .exif
        .and_then(|raw| metadata::clean_exif(&raw, width as u32, height as u32));
    fs::create_dir_all(out_dir).map_err(|e| Error::Write(format!("{}: {e}", out_dir.display())))?;
    let mut small = Thumbnail::default();
    let mut rows: Box<dyn Rows + '_> = source;
    if let Some(limit) = preview {
        rows = Box::new(Tap::new(rows, limit, &mut small));
    }
    let mut file = unfinished_file(out_dir)?;
    let extras = Extras {
        exif: exif.as_deref(),
        icc: carried.icc.as_deref(),
    };
    encode::write(&mut *rows, Format::Png, 100, extras, file.as_file_mut())?;
    drop(rows);
    let output = save_as_new(file, input, out_dir, change, Format::Png)?;
    Ok(Outcome {
        output,
        width,
        height,
        device: "CPU".into(),
        seconds: started.elapsed().as_secs_f64(),
        preview: preview.map(|_| small),
    })
}

/// Makes `edits` permanent on a result this engine saved as PNG, writing a new
/// PNG in `out_dir`. Large pictures are processed row by row.
pub fn apply_file(
    input: &Path,
    edits: &Edits,
    out_dir: &Path,
    preview: Option<usize>,
) -> Result<Outcome> {
    let started = Instant::now();
    let saved = encode::reopen(input)?;
    let rows = edit::apply(saved.rows, edits)?;
    let carried = Carried {
        exif: saved.exif,
        icc: saved.icc,
    };
    finish(input, rows, carried, out_dir, "edit", preview, started)
}

/// How many tiles a picture of this size takes, for estimates.
pub fn tiles(width: usize, height: usize, side: usize) -> usize {
    tile::tile_count(width, height, side)
}

/// The part of an output's name that marks it as EyeRobot's.
pub const NAME_MARK: &str = "-eyerobot-";

/// Whether EyeRobot made this file, judging by its name.
fn is_result(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().contains(NAME_MARK))
}

/// The pictures directly inside a folder, in name order. Earlier results found
/// there are left out, so that a folder can be run again.
pub fn pictures_in(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.is_file() && Format::from_path(p).is_some() && !is_result(p))
        .collect();
    found.sort();
    Ok(found)
}

/// The most of an input's name, in bytes, that is carried into other names. File
/// names are limited to 255 bytes, and a suffix has to fit too.
const MAX_STEM: usize = 120;

/// `name` cut to a length that is safe to build file names on. What EyeRobot
/// added before is dropped, so that names do not grow with every step.
pub fn short_stem(name: &str) -> &str {
    let name = match name.find(NAME_MARK) {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    };
    let mut end = name.len().min(MAX_STEM);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

/// Gives the finished file a name that no existing file has (requirement IO-7).
fn save_as_new(
    mut temporary: tempfile::NamedTempFile,
    input: &Path,
    out_dir: &Path,
    change: &str,
    format: Format,
) -> Result<PathBuf> {
    let full = input
        .file_stem()
        .map_or_else(|| "picture".into(), |s| s.to_string_lossy());
    let stem = short_stem(&full);
    for attempt in 1..1000 {
        let number = if attempt == 1 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let path = out_dir.join(format!(
            "{stem}{NAME_MARK}{change}{number}.{}",
            format.extension()
        ));
        match temporary.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(refused) if refused.error.kind() == std::io::ErrorKind::AlreadyExists => {
                temporary = refused.file;
            }
            Err(refused) => {
                return Err(Error::Write(format!(
                    "{}: {}",
                    path.display(),
                    refused.error
                )))
            }
        }
    }
    Err(Error::Write(format!(
        "{} already holds too many versions of {stem}",
        out_dir.display()
    )))
}
