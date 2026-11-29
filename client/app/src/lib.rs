//! The Tauri shell: picks a picture, runs the engine and, when asked, saves the
//! result or puts it in place of the original.
mod background;
mod batch;
#[cfg(not(target_os = "android"))]
pub mod desktop;
mod media;
mod open;

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, TryLockError,
    },
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use eyerobot_engine::{
    bench, cpu_threads,
    device::State as Devices,
    edit::{self, Edits},
    encode::{self, Extras, Format},
    gpus,
    job::{self, Event, Settings},
    models::{self, Choice},
    rows::{Buffer, Thumbnail},
    Device, Error, Rgb,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::FilePath;

/// The longer side of the picture shown for a result. Larger results are
/// shrunk for the screen; the saved file is always full size.
const PREVIEW_SIDE: usize = 4096;
/// The longer side of the copy that is redrawn while sliders move.
const EDIT_SIDE: usize = 1280;
/// The largest result a step may make. A 12-megapixel photo at 4× is 192
/// million; beyond this a step takes very long and a phone struggles.
const MAX_RESULT_PIXELS: u64 = 300_000_000;

/// A picture to preview edits on, in two sizes.
struct Base {
    /// For zooming in.
    large: Thumbnail,
    /// For live editing.
    small: Thumbnail,
}

impl Base {
    fn new(large: Thumbnail) -> Result<Arc<Base>, String> {
        let small =
            edit::preview(&large, &Edits::default(), EDIT_SIDE).map_err(|e| e.to_string())?;
        Ok(Arc::new(Base { large, small }))
    }
}

/// A picture the user chose.
struct Source {
    file: FilePath,
    /// With an extension that matches the contents.
    name: String,
    bytes: Vec<u8>,
    /// Width and height, the right way up.
    size: (usize, usize),
    /// `bytes` are a copy decoded from a HEIC file.
    from_heic: bool,
}

/// The latest result, waiting in the app's cache. Further steps start from it,
/// and it can be saved. It is kept as PNG, so repeating loses nothing; it is
/// converted to the original's format only when saved.
#[derive(Clone)]
struct Ready {
    working: PathBuf,
    /// Where the chosen picture came from, and a copy of what it holds.
    source: FilePath,
    original: PathBuf,
    /// The chosen picture's name without extension, and its format.
    stem: String,
    format: Format,
    /// The original is a HEIC file, so it cannot be written over.
    from_heic: bool,
    width: usize,
    height: usize,
    /// What has been done to it, such as "4×" or "½".
    steps: Vec<String>,
    /// How many times longer each side has become through those steps. Cropping
    /// does not count: it removes picture without changing its scale.
    net_scale: f64,
}

#[derive(Default)]
struct Jobs {
    /// Held while anything reads or writes the pictures: one thing at a time.
    busy: Mutex<()>,
    cancel: AtomicBool,
    /// Numbers each step's folder.
    count: AtomicUsize,
    picked: Mutex<Option<Source>>,
    ready: Mutex<Option<Ready>>,
    /// The chosen picture and the latest result, for previewing edits.
    before: Mutex<Option<Arc<Base>>>,
    after: Mutex<Option<Arc<Base>>>,
    /// The picture as it went into the first enhancement, reshaped along with
    /// the result, so that the two can be compared point for point.
    reference: Mutex<Option<Arc<Thumbnail>>>,
    /// The pictures of a batch, if several were chosen.
    batch: Mutex<Vec<FilePath>>,
    /// Files handed to the app that have not been opened yet.
    incoming: Mutex<Vec<FilePath>>,
}

#[derive(Deserialize)]
struct Request {
    model: String,
    scale: usize,
    denoise: f32,
    /// Adjustments made before enhancing.
    #[serde(default)]
    edits: Edits,
}

#[derive(Serialize)]
struct Finished {
    width: usize,
    height: usize,
    device: String,
    seconds: f64,
    /// The result as a data URL.
    preview: String,
    /// Everything done since the chosen picture, such as "4× → ½".
    steps: String,
    /// Why the original cannot be replaced, if it cannot.
    no_replace: Option<String>,
    net_scale: f64,
    /// The largest result a further step may make.
    max_pixels: u64,
    can_decimate: bool,
    notes: Vec<String>,
}

/// Enhances one picture of a batch and puts it in the pictures folder.
fn batch_one(
    app: &AppHandle,
    jobs: &Jobs,
    request: &Request,
    file: &FilePath,
    background: &mut background::Job,
) -> Result<String, batch::Failure> {
    let failed = batch::Failure::Failed;
    let folder = work_dir(app).map_err(failed)?.join("batch");
    let _ = fs::remove_dir_all(&folder);
    let mut attempt = || {
        let open::Loaded {
            bytes,
            name,
            from_heic,
        } = open::read_picture(app, file).map_err(failed)?;
        let format = open::Loaded::format(&name, from_heic);
        fs::create_dir_all(&folder).map_err(|e| failed(e.to_string()))?;
        let input = folder.join(name);
        fs::write(&input, bytes).map_err(|e| failed(e.to_string()))?;
        let mut settings =
            settings(request, Edits::default(), folder.join("out")).map_err(failed)?;
        // Straight to the picture's own format, with nothing to show. (Left
        // unset, a result too large for it becomes PNG instead of failing.)
        (settings.format, settings.preview) = (format.filter(|_| from_heic), None);
        let mut notes = Vec::new();
        let outcome = job::enhance_file(
            &input,
            &settings,
            &mut devices(app),
            &jobs.cancel,
            &mut relay(app, &mut notes, Some(background)),
        )
        .map_err(|e| match e {
            Error::Cancelled => batch::Failure::Cancelled,
            other => failed(other.to_string()),
        })?;
        let to = results_dir(app).map_err(failed)?;
        let saved = copy_as_new(&outcome.output, &to).map_err(failed)?;
        notes.insert(0, saved.display().to_string());
        Ok(notes.join("\n"))
    };
    let outcome = attempt();
    let _ = fs::remove_dir_all(&folder);
    outcome
}

/// Enhances and saves every picture of the batch.
fn run_whole_batch(app: &AppHandle, request: &Request) -> Result<batch::Summary, String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    jobs.cancel.store(false, Ordering::Relaxed);
    let files = jobs.batch.lock().map_err(|e| e.to_string())?.clone();
    if files.is_empty() {
        return Err("choose some pictures first".into());
    }
    let mut background = background::Job::start(app, "Starting a batch");
    let summary = batch::run(
        files.len(),
        &jobs.cancel,
        |index| {
            background.part(format!("Picture {} of {}", index + 1, files.len()));
            batch_one(app, &jobs, request, &files[index], &mut background)
        },
        |news| {
            let _ = app.emit("batch", news);
        },
    );
    // Someone who stopped the batch needs no telling.
    if summary.cancelled == 0 {
        background.finish(summary.announcement());
    }
    Ok(summary)
}

#[tauri::command]
async fn run_batch(app: AppHandle, request: Request) -> Result<batch::Summary, String> {
    tauri::async_runtime::spawn_blocking(move || run_whole_batch(&app, &request))
        .await
        .map_err(|e| e.to_string())?
}

fn results_dir(app: &AppHandle) -> Result<PathBuf, String> {
    // Tauri's picture folder on Android is private to the app; the gallery
    // shows this one. Android 11 and newer let an app add pictures to it.
    let pictures = if cfg!(target_os = "android") {
        PathBuf::from("/storage/emulated/0/Pictures")
    } else {
        // A system need not say where pictures go; then it is the usual place.
        app.path()
            .picture_dir()
            .or_else(|_| app.path().home_dir().map(|home| home.join("Pictures")))
            .map_err(|e| format!("no folder for pictures: {e}"))?
    };
    Ok(pictures.join("EyeRobot"))
}

/// Copies `from` into `dir` under its own name, or a numbered one if taken.
fn copy_as_new(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, extension) = (part(from.file_stem()), part(from.extension()));
    for number in 1..1000 {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-{number}")
        };
        let to = dir.join(format!("{stem}{suffix}.{extension}"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)
        {
            Ok(mut file) => {
                let copied =
                    fs::File::open(from).and_then(|mut f| std::io::copy(&mut f, &mut file));
                return match copied {
                    Ok(_) => Ok(to),
                    Err(e) => {
                        let _ = fs::remove_file(&to);
                        Err(format!("{}: {e}", to.display()))
                    }
                };
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", to.display())),
        }
    }
    Err(format!("{} is full of copies of {stem}", dir.display()))
}

fn show(preview: &Thumbnail) -> Result<String, String> {
    let (format, mime) = if preview.channels == 4 {
        (Format::Png, "png")
    } else {
        (Format::Jpeg, "jpeg")
    };
    let mut rows = Buffer::new(
        preview.width,
        preview.height,
        preview.channels,
        preview.data.clone(),
    );
    let mut bytes = Vec::new();
    let extras = Extras {
        exif: None,
        icc: None,
    };
    encode::write(&mut rows, format, 92, extras, &mut bytes).map_err(|e| e.to_string())?;
    Ok(format!("data:image/{mime};base64,{}", BASE64.encode(bytes)))
}

/// The app's folder for pictures in progress.
fn work_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(cache.join("job"))
}

/// The format a result is saved in: the original's, unless that cannot hold it.
fn final_format(ready: &Ready, edits: &Edits) -> Format {
    let (width, height) = edits.size(ready.width, ready.height);
    match job::format_problem(ready.format, width, height) {
        None => ready.format,
        Some(_) => Format::Png,
    }
}

fn replace_problem(app: &AppHandle, ready: &Ready, edits: &Edits) -> Option<String> {
    if ready.from_heic {
        return Some("EyeRobot cannot write HEIC files; save a copy instead".into());
    }
    if final_format(ready, edits) != ready.format {
        return Some(format!(
            "the result is too big to save as {}",
            ready.format.extension().to_uppercase()
        ));
    }
    media::replace_problem(app, &ready.source)
}

/// Takes the "one thing at a time" lock, or says that something is running. A
/// step that crashed while holding it does not block the ones after.
fn claim(jobs: &Jobs) -> Result<MutexGuard<'_, ()>, String> {
    match jobs.busy.try_lock() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::Poisoned(crashed)) => Ok(crashed.into_inner()),
        Err(TryLockError::WouldBlock) => Err("still working".into()),
    }
}

enum Step {
    /// Enhance the chosen picture, starting afresh.
    Enhance(Request),
    /// Enhance the latest result again.
    Repeat(Request),
    /// Halve the latest result's width and height.
    Decimate,
    /// Make the edits on the latest result permanent.
    Apply(Edits),
}

/// Where a chain of steps begins: the chosen picture, copied into the cache.
fn begin(app: &AppHandle, jobs: &Jobs) -> Result<Ready, String> {
    let picked = jobs.picked.lock().map_err(|e| e.to_string())?;
    let picked = picked.as_ref().ok_or("choose a picture first")?;
    let folder = work_dir(app)?.join("original");
    let text = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&folder).map_err(text)?;
    let original = folder.join(&picked.name);
    fs::write(&original, &picked.bytes).map_err(text)?;
    let format =
        open::Loaded::format(&picked.name, picked.from_heic).ok_or("unknown kind of picture")?;
    Ok(Ready {
        working: original.clone(),
        source: picked.file.clone(),
        stem: job::short_stem(
            &Path::new(&picked.name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy(),
        )
        .to_owned(),
        original,
        format,
        from_heic: picked.from_heic,
        width: 0,
        height: 0,
        steps: Vec::new(),
        net_scale: 1.0,
    })
}

/// Passes news from a running job on to the user interface, keeping warnings.
fn relay<'a, 'job: 'a>(
    app: &'a AppHandle,
    notes: &'a mut Vec<String>,
    mut job: Option<&'a mut background::Job<'job>>,
) -> impl FnMut(Event) + use<'a, 'job> {
    move |event| match event {
        Event::Warning(note) => notes.push(note.to_owned()),
        Event::Starting { device, .. } => {
            let _ = app.emit("starting", device);
        }
        Event::Progress { done, total } => {
            let _ = app.emit("progress", (done, total));
            if let Some(job) = &mut job {
                job.progress(done, total);
            }
        }
    }
}

/// Where the device choices are remembered.
fn devices(app: &AppHandle) -> Devices {
    app.path()
        .app_data_dir()
        .map_or_else(|_| Devices::in_memory(), |dir| Devices::open(&dir))
}

/// The engine's settings for a request. Results are kept as PNG in `folder`.
fn settings(request: &Request, edits: Edits, folder: PathBuf) -> Result<Settings, String> {
    Ok(Settings {
        edits,
        max_result_pixels: Some(MAX_RESULT_PIXELS),
        choice: Choice::from_id(&request.model).ok_or("unknown model")?,
        scale: request.scale,
        denoise: request.denoise,
        format: Some(Format::Png),
        out_dir: Some(folder),
        preview: Some(PREVIEW_SIDE),
        ..Settings::default()
    })
}

/// Runs one step. If it fails or is cancelled, the latest result stays.
fn run_step(app: &AppHandle, step: Step) -> Result<Finished, String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    jobs.cancel.store(false, Ordering::Relaxed);

    let previous = jobs.ready.lock().map_err(|e| e.to_string())?.clone();
    let mut ready = match &step {
        Step::Enhance(_) => begin(app, &jobs)?,
        _ => previous.clone().ok_or("there is no result yet")?,
    };
    let input = ready.working.clone();
    let number = jobs.count.fetch_add(1, Ordering::Relaxed);
    let folder = work_dir(app)?.join(format!("step-{number}"));

    let mut background = background::Job::start(
        app,
        match step {
            Step::Enhance(_) | Step::Repeat(_) => "Enhancing a picture",
            Step::Decimate => "Decimating a picture",
            Step::Apply(_) => "Applying edits",
        },
    );
    let mut notes = Vec::new();
    let mut labels = Vec::new();
    let outcome = match &step {
        Step::Enhance(request) | Step::Repeat(request) => {
            // Repeating works on the result as it is: edits before enhancing
            // have been applied already, and edits after it are not yet part of
            // the picture.
            let edits = match &step {
                Step::Enhance(request) => request.edits.clone(),
                _ => Edits::default(),
            };
            if !edits.is_none() {
                labels.push("edit".to_owned());
            }
            labels.push(format!("{}×", request.scale));
            job::enhance_file(
                &input,
                &settings(request, edits, folder.clone())?,
                &mut devices(app),
                &jobs.cancel,
                &mut relay(app, &mut notes, Some(&mut background)),
            )
        }
        Step::Decimate => {
            labels.push("½".to_owned());
            job::shrink_file(&input, 2, &folder, Some(PREVIEW_SIDE))
        }
        Step::Apply(edits) => {
            labels.push("edit".to_owned());
            job::apply_file(&input, edits, &folder, Some(PREVIEW_SIDE))
        }
    };
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = fs::remove_dir_all(&folder);
            if !matches!(error, Error::Cancelled) {
                background.finish(format!("A picture could not be finished: {error}"));
            }
            return Err(error.to_string());
        }
    };
    let base = Base::new(outcome.preview.ok_or("no preview was made")?)?;
    let preview = show(&base.large)?;
    // Enhancing starts a new comparison; reshaping the result reshapes the
    // picture it is compared with.
    let reference = match &step {
        Step::Enhance(request) => {
            let chosen = jobs.before.lock().map_err(|e| e.to_string())?.clone();
            let chosen = chosen.ok_or("choose a picture first")?;
            Some(edit::preview(&chosen.large, &request.edits, PREVIEW_SIDE))
        }
        Step::Apply(edits) => {
            let old = jobs.reference.lock().map_err(|e| e.to_string())?.clone();
            old.map(|old| edit::preview(&old, &edits.shape_only(), PREVIEW_SIDE))
        }
        Step::Repeat(_) | Step::Decimate => None,
    }
    .transpose()
    .map_err(|e| e.to_string())?;

    ready.working = outcome.output;
    (ready.width, ready.height) = (outcome.width, outcome.height);
    ready.steps.append(&mut labels);
    ready.net_scale *= match &step {
        Step::Enhance(request) | Step::Repeat(request) => request.scale as f64,
        Step::Decimate => 0.5,
        Step::Apply(_) => 1.0,
    };
    if final_format(&ready, &Edits::default()) != ready.format {
        notes.push(format!(
            "Too big for {}, so it will be saved as PNG.",
            ready.format.extension().to_uppercase()
        ));
    }
    let finished = Finished {
        width: ready.width,
        height: ready.height,
        device: outcome.device,
        seconds: outcome.seconds,
        preview,
        steps: ready.steps.join(" → "),
        no_replace: replace_problem(app, &ready, &Edits::default()),
        net_scale: ready.net_scale,
        max_pixels: MAX_RESULT_PIXELS,
        can_decimate: ready.width.min(ready.height) >= 2,
        notes,
    };
    *jobs.ready.lock().map_err(|e| e.to_string())? = Some(ready);
    *jobs.after.lock().map_err(|e| e.to_string())? = Some(base);
    if let Some(reference) = reference {
        *jobs.reference.lock().map_err(|e| e.to_string())? = Some(Arc::new(reference));
    }
    // The step before is no longer needed.
    if let Some(old) = previous.and_then(|p| p.working.parent().map(Path::to_owned)) {
        let _ = fs::remove_dir_all(old);
    }
    background.finish("Your picture is ready.".into());
    Ok(finished)
}

/// Converts the latest result, with `edits`, to the format it is saved in.
fn export(app: &AppHandle, ready: &Ready, edits: &Edits) -> Result<PathBuf, String> {
    let folder = work_dir(app)?.join("export");
    let _ = fs::remove_dir_all(&folder);
    let text = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&folder).map_err(text)?;
    let format = final_format(ready, edits);
    let path = folder.join(format!("{}-eyerobot.{}", ready.stem, format.extension()));
    let mut file = fs::File::create(&path).map_err(text)?;
    encode::convert(
        &ready.working,
        edits,
        format,
        encode::default_quality(format),
        &mut file,
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Puts a copy of the result in the pictures folder and says where.
fn save_copy(app: &AppHandle, edits: &Edits) -> Result<String, String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    let ready = jobs.ready.lock().map_err(|e| e.to_string())?.clone();
    let ready = ready.ok_or("there is no result to save")?;
    let saved = copy_as_new(&export(app, &ready, edits)?, &results_dir(app)?)?;
    Ok(saved.display().to_string())
}

/// Offers the result to other apps, in the format it would be saved in.
fn share_result(app: &AppHandle, edits: &Edits) -> Result<(), String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    let ready = jobs.ready.lock().map_err(|e| e.to_string())?.clone();
    let ready = ready.ok_or("there is no result to share")?;
    let result = export(app, &ready, edits)?;
    // Kept apart from the working folder: the other app reads it later.
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let folder = cache.join("share");
    let _ = fs::remove_dir_all(&folder);
    let copy = copy_as_new(&result, &folder)?;
    let mime = match final_format(&ready, edits) {
        Format::Png => "image/png",
        Format::Jpeg => "image/jpeg",
        Format::Webp => "image/webp",
    };
    media::share(app, &copy, mime)
}

#[tauri::command]
async fn share(app: AppHandle, edits: Edits) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || share_result(&app, &edits))
        .await
        .map_err(|e| e.to_string())?
}

/// Writes the result over the original. The user has confirmed this.
fn replace_original(app: &AppHandle, edits: &Edits) -> Result<(), String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    let ready = jobs.ready.lock().map_err(|e| e.to_string())?.clone();
    let ready = ready.ok_or("there is no result to save")?;
    if let Some(why) = replace_problem(app, &ready, edits) {
        return Err(why);
    }
    let result = export(app, &ready, edits)?;
    media::replace(app, &ready.source, &result, &ready.original)?;
    // Remember what the original holds now, for further steps.
    let bytes = fs::read(&result).map_err(|e| e.to_string())?;
    fs::write(&ready.original, &bytes).map_err(|e| e.to_string())?;
    if let Some(picked) = jobs.picked.lock().map_err(|e| e.to_string())?.as_mut() {
        picked.bytes = bytes;
        // The result may be a different size from what it replaced.
        picked.size = edits.size(ready.width, ready.height);
    }
    Ok(())
}

#[tauri::command]
async fn save(app: AppHandle, edits: Edits) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || save_copy(&app, &edits))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn replace(app: AppHandle, edits: Edits) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || replace_original(&app, &edits))
        .await
        .map_err(|e| e.to_string())?
}

/// The picture at one stage with `edits` applied, for the screen. `large` asks
/// for the size used when zooming.
fn render(app: &AppHandle, stage: &str, edits: &Edits, large: bool) -> Result<String, String> {
    let jobs: State<Jobs> = app.state();
    let slot = match stage {
        "before" => &jobs.before,
        _ => &jobs.after,
    };
    let base = slot.lock().map_err(|e| e.to_string())?.clone();
    let base = base.ok_or("there is no picture to edit")?;
    let (picture, limit) = if large {
        (&base.large, PREVIEW_SIDE)
    } else {
        (&base.small, EDIT_SIDE)
    };
    show(&edit::preview(picture, edits, limit).map_err(|e| e.to_string())?)
}

#[tauri::command]
async fn preview(
    app: AppHandle,
    stage: String,
    edits: Edits,
    large: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || render(&app, &stage, &edits, large))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Comparison {
    /// Both as data URLs, showing the same part of the picture.
    before: String,
    after: String,
}

/// The result, with `edits`, beside the picture it was made from.
fn comparison(app: &AppHandle, edits: &Edits) -> Result<Comparison, String> {
    let jobs: State<Jobs> = app.state();
    let reference = jobs.reference.lock().map_err(|e| e.to_string())?.clone();
    let after = jobs.after.lock().map_err(|e| e.to_string())?.clone();
    let (Some(reference), Some(after)) = (reference, after) else {
        return Err("there is no result to compare yet".into());
    };
    let side = |picture: &Thumbnail, edits: &Edits| {
        show(&edit::preview(picture, edits, PREVIEW_SIDE).map_err(|e| e.to_string())?)
    };
    Ok(Comparison {
        before: side(&reference, &edits.shape_only())?,
        after: side(&after.large, edits)?,
    })
}

#[tauri::command]
async fn compare(app: AppHandle, edits: Edits) -> Result<Comparison, String> {
    tauri::async_runtime::spawn_blocking(move || comparison(&app, &edits))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Spot {
    /// The picture, with the edits, to choose a part of.
    picture: String,
    /// The size of that part, as fractions of the picture's width and height.
    width: f32,
    height: f32,
}

/// What is needed to choose where a quick preview looks.
fn spot(app: &AppHandle, edits: &Edits) -> Result<Spot, String> {
    let jobs: State<Jobs> = app.state();
    let before = jobs.before.lock().map_err(|e| e.to_string())?.clone();
    let before = before.ok_or("choose a picture first")?;
    let picture = edit::preview(&before.large, edits, EDIT_SIDE).map_err(|e| e.to_string())?;
    // The part is measured in pixels of the picture itself, not of this copy.
    let full = jobs.picked.lock().map_err(|e| e.to_string())?;
    let (width, height) = full.as_ref().ok_or("choose a picture first")?.size;
    let (width, height) = edits.size(width, height);
    let (part_w, part_h) = job::sample_size(width, height);
    Ok(Spot {
        picture: show(&picture)?,
        width: part_w as f32 / width as f32,
        height: part_h as f32 / height as f32,
    })
}

#[tauri::command]
async fn preview_spot(app: AppHandle, edits: Edits) -> Result<Spot, String> {
    tauri::async_runtime::spawn_blocking(move || spot(&app, &edits))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Sampled {
    before: String,
    after: String,
    device: String,
    seconds: f64,
}

/// Enhances one part of the chosen picture, leaving any result as it is.
fn run_sample(app: &AppHandle, request: &Request, x: f32, y: f32) -> Result<Sampled, String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    jobs.cancel.store(false, Ordering::Relaxed);
    let input = begin(app, &jobs)?.working;
    let folder = work_dir(app)?.join("sample");
    let mut notes = Vec::new();
    let sample = job::sample(
        &input,
        &settings(request, request.edits.clone(), folder.clone())?,
        (x, y),
        &mut devices(app),
        &jobs.cancel,
        &mut relay(app, &mut notes, None),
    );
    let _ = fs::remove_dir_all(&folder);
    let sample = sample.map_err(|e| e.to_string())?;
    Ok(Sampled {
        before: show(&sample.before)?,
        after: show(&sample.outcome.preview.ok_or("no preview was made")?)?,
        device: sample.outcome.device,
        seconds: sample.outcome.seconds,
    })
}

#[tauri::command]
async fn sample(app: AppHandle, request: Request, x: f32, y: f32) -> Result<Sampled, String> {
    tauri::async_runtime::spawn_blocking(move || run_sample(&app, &request, x, y))
        .await
        .map_err(|e| e.to_string())?
}

async fn step(app: AppHandle, step: Step) -> Result<Finished, String> {
    tauri::async_runtime::spawn_blocking(move || run_step(&app, step))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn enhance(app: AppHandle, request: Request) -> Result<Finished, String> {
    step(app, Step::Enhance(request)).await
}

#[tauri::command]
async fn repeat(app: AppHandle, request: Request) -> Result<Finished, String> {
    step(app, Step::Repeat(request)).await
}

#[tauri::command]
async fn decimate(app: AppHandle) -> Result<Finished, String> {
    step(app, Step::Decimate).await
}

#[tauri::command]
async fn apply(app: AppHandle, edits: Edits) -> Result<Finished, String> {
    step(app, Step::Apply(edits)).await
}

#[tauri::command]
fn cancel(jobs: State<Jobs>) {
    jobs.cancel.store(true, Ordering::Relaxed);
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
    run_with(Vec::new())
}

/// Runs the app, opening `files`, which were named when it was started.
pub fn run_with(files: Vec<PathBuf>) {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(media::init())
        .manage(Jobs::default())
        .setup(|app| {
            let files = files.into_iter().map(FilePath::Path).collect();
            open::receive(app.handle(), files);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Pictures or folders dropped on the window (requirement F-5).
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let files = paths.iter().cloned().map(FilePath::Path).collect();
                open::receive(window.app_handle(), files);
            }
        })
        .invoke_handler(tauri::generate_handler![
            open::choose,
            open::platform,
            open::set_menu,
            open::collect_shared,
            share,
            open::waiting,
            open::open_incoming,
            open::dismiss_incoming,
            run_batch,
            enhance,
            repeat,
            decimate,
            apply,
            preview,
            compare,
            preview_spot,
            sample,
            cancel,
            save,
            replace
        ])
        .run(tauri::generate_context!())
        .expect("EyeRobot could not start");
}
