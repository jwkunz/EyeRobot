//! Opening pictures: from the pickers, and from whatever else hands the app files.
use std::{fs, path::Path};

use eyerobot_engine::{decode, encode::Format, heif, job};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath, PickerMode};
use tauri_plugin_fs::FsExt;

use crate::{claim, media, show, work_dir, Base, Jobs, Source, PREVIEW_SIDE};

#[derive(Serialize)]
pub struct Picked {
    name: String,
    /// The picture as a data URL, to show it.
    preview: String,
}

/// The kind of picture, judged by its first bytes: (MIME subtype, extension).
fn kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG") {
        Some(("png", "png"))
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("jpeg", "jpg"))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(("webp", "webp"))
    } else {
        None
    }
}

/// A file name for the picture, without an extension. Android hands over an
/// address rather than a name: `known` is the name its provider gives, and
/// without one the address's last number or word will do.
fn stem(file: &FilePath, known: Option<&str>) -> String {
    let text = match file {
        _ if known.is_some() => Path::new(known.unwrap_or_default())
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        FilePath::Path(path) => path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        FilePath::Url(url) => {
            let last = url.path().rsplit('/').next().unwrap_or_default();
            // "image%3A12345" means "image:12345".
            let last = last.rsplit("%3A").next().unwrap_or_default();
            Path::new(last)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        }
    };
    // Names from other apps could be anything, so make them safe to use.
    let clean: String = text
        .chars()
        .map(|c| {
            if matches!(c, '/' | '%') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let clean = job::short_stem(clean.trim_start_matches('.')).to_owned();
    if clean.is_empty() {
        "picture".into()
    } else {
        clean
    }
}

/// The system's file picker, showing pictures.
fn picker(app: &AppHandle) -> FileDialogBuilder<Wry> {
    let kinds: &[&str] = if cfg!(target_os = "android") {
        &["png", "jpg", "jpeg", "webp", "heic", "heif"]
    } else {
        &["png", "jpg", "jpeg", "webp"]
    };
    app.dialog()
        .file()
        .add_filter("Pictures", kinds)
        .set_picker_mode(PickerMode::Image)
}

/// A picture as the engine will read it.
pub struct Loaded {
    pub bytes: Vec<u8>,
    /// A file name whose extension matches the contents.
    pub name: String,
    /// Whether `bytes` are a copy decoded from a HEIC file, which results cannot
    /// be written back into.
    pub from_heic: bool,
}

impl Loaded {
    /// The format results are saved in: the picture's own, and JPEG for HEIC,
    /// which cannot be written.
    pub fn format(name: &str, from_heic: bool) -> Option<Format> {
        if from_heic {
            Some(Format::Jpeg)
        } else {
            Format::from_path(Path::new(name))
        }
    }
}

/// Turns a HEIC picture into PNG with the system's decoder, keeping the camera
/// details and dropping the location.
fn from_heic(app: &AppHandle, heic: &[u8]) -> Result<Vec<u8>, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let folder = cache.join("heic");
    let text = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&folder).map_err(text)?;
    let (input, output) = (folder.join("in.heic"), folder.join("out.png"));
    let decoded = fs::write(&input, heic)
        .map_err(text)
        .and_then(|()| media::decode_heif(app, &input, &output))
        .and_then(|()| fs::read(&output).map_err(text));
    let _ = fs::remove_dir_all(&folder);
    Ok(heif::carry_exif(heic, decoded?))
}

/// Reads a picture natively. (The web view on Android can be refused when it reads
/// a picked file itself.)
pub fn read_picture(app: &AppHandle, file: &FilePath) -> Result<Loaded, String> {
    let mut bytes = app
        .fs()
        .read(file.clone())
        .map_err(|e| format!("could not read that picture: {e}"))?;
    let heic = heif::is_heif(&bytes);
    if heic {
        bytes = from_heic(app, &bytes)?;
    }
    let (_, extension) = kind(&bytes).ok_or(if cfg!(target_os = "android") {
        "that is not a PNG, JPEG, WebP or HEIC picture"
    } else {
        "that is not a PNG, JPEG or WebP picture"
    })?;
    let known = media::name(app, file);
    Ok(Loaded {
        bytes,
        name: format!("{}.{extension}", stem(file, known.as_deref())),
        from_heic: heic,
    })
}

/// Forgets the chosen picture or batch and everything made from it.
pub fn forget(app: &AppHandle, jobs: &Jobs) -> Result<(), String> {
    *jobs.ready.lock().map_err(|e| e.to_string())? = None;
    *jobs.picked.lock().map_err(|e| e.to_string())? = None;
    *jobs.before.lock().map_err(|e| e.to_string())? = None;
    *jobs.after.lock().map_err(|e| e.to_string())? = None;
    *jobs.reference.lock().map_err(|e| e.to_string())? = None;
    jobs.batch.lock().map_err(|e| e.to_string())?.clear();
    let _ = fs::remove_dir_all(work_dir(app)?);
    Ok(())
}

/// Makes `file` the chosen picture.
fn open_picture(app: &AppHandle, jobs: &Jobs, file: FilePath) -> Result<Picked, String> {
    // If this one cannot be read, what was there stays.
    let Loaded {
        bytes,
        name,
        from_heic,
    } = read_picture(app, &file)?;
    // Decode it now: the preview then shows exactly what will be edited.
    let trial = work_dir(app)?.join("trial");
    fs::create_dir_all(&trial).map_err(|e| e.to_string())?;
    let copy = trial.join(&name);
    fs::write(&copy, &bytes).map_err(|e| e.to_string())?;
    let picture = decode::load(&copy);
    let _ = fs::remove_dir_all(&trial);
    let picture = picture.map_err(|e| e.to_string())?;
    let size = (picture.rgb.width, picture.rgb.height);
    let base = Base::new(picture.thumbnail(PREVIEW_SIDE).map_err(|e| e.to_string())?)?;
    let preview = show(&base.small)?;
    // Show the user's own file name, not that of the copy decoded from it.
    let shown = match name.rsplit_once('.') {
        Some((stem, _)) if from_heic => format!("{stem}.heic"),
        _ => name.clone(),
    };
    // A result belongs to the picture it came from.
    forget(app, jobs)?;
    *jobs.before.lock().map_err(|e| e.to_string())? = Some(base);
    *jobs.picked.lock().map_err(|e| e.to_string())? = Some(Source {
        file,
        name,
        bytes,
        size,
        from_heic,
    });
    Ok(Picked {
        name: shown,
        preview,
    })
}

/// What opening some files led to: one picture to work on, or a batch.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Opened {
    Picture(Picked),
    /// The names of the pictures waiting.
    Batch(Vec<String>),
}

/// Opens what the user chose: one file is worked on by itself, several form a
/// batch. Folders stand for the pictures in them.
pub fn open_files(app: &AppHandle, files: Vec<FilePath>) -> Result<Option<Opened>, String> {
    let jobs: State<Jobs> = app.state();
    let _busy = claim(&jobs)?;
    let mut all = Vec::new();
    for file in files {
        match &file {
            FilePath::Path(path) if path.is_dir() => {
                let found =
                    job::pictures_in(path).map_err(|e| format!("{}: {e}", path.display()))?;
                if found.is_empty() {
                    return Err(format!("there are no pictures in {}", path.display()));
                }
                all.extend(found.into_iter().map(FilePath::Path));
            }
            _ => all.push(file),
        }
    }
    match all.len() {
        0 => Ok(None),
        1 => open_picture(app, &jobs, all.remove(0)).map(|p| Some(Opened::Picture(p))),
        _ => {
            let names = all.iter().map(|file| display_name(app, file)).collect();
            forget(app, &jobs)?;
            *jobs.batch.lock().map_err(|e| e.to_string())? = all;
            Ok(Some(Opened::Batch(names)))
        }
    }
}

/// How a batch lists a picture before it is read.
fn display_name(app: &AppHandle, file: &FilePath) -> String {
    match file {
        FilePath::Path(path) => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        FilePath::Url(_) => media::name(app, file).unwrap_or_else(|| stem(file, None)),
    }
}

/// Shows the file picker for one picture.
fn pick(app: &AppHandle) -> Result<Option<Opened>, String> {
    match picker(app).blocking_pick_file() {
        Some(file) => open_files(app, vec![file]),
        None => Ok(None),
    }
}

/// Shows the file picker for several pictures.
fn pick_several(app: &AppHandle) -> Result<Option<Opened>, String> {
    open_files(app, picker(app).blocking_pick_files().unwrap_or_default())
}

/// Shows the folder picker. Android has none.
fn pick_folder(app: &AppHandle) -> Result<Option<Opened>, String> {
    #[cfg(not(target_os = "android"))]
    let folder = app.dialog().file().blocking_pick_folder();
    #[cfg(target_os = "android")]
    let folder: Option<FilePath> = None;
    open_files(app, folder.into_iter().collect())
}

/// Which of the pickers to show: "one", "several" or "folder".
#[tauri::command]
pub async fn choose(app: AppHandle, which: String) -> Result<Option<Opened>, String> {
    tauri::async_runtime::spawn_blocking(move || match which.as_str() {
        "several" => pick_several(&app),
        "folder" => pick_folder(&app),
        _ => pick(&app),
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What this system offers, which decides what the user interface shows.
#[derive(Serialize)]
pub struct Platform {
    /// Whether a whole folder can be chosen.
    folders: bool,
    /// For an AppImage, whether the applications menu starts it; `null` when
    /// there is no menu entry to offer.
    menu: Option<bool>,
    /// Whether results can be shared with other apps.
    share: bool,
}

fn in_menu() -> Option<bool> {
    #[cfg(not(target_os = "android"))]
    {
        let program = crate::desktop::appimage()?;
        Some(crate::desktop::Menu::new().ok()?.holds(&program))
    }
    #[cfg(target_os = "android")]
    None
}

#[tauri::command]
pub fn platform() -> Platform {
    Platform {
        folders: !cfg!(target_os = "android"),
        menu: in_menu(),
        share: cfg!(target_os = "android"),
    }
}

/// Adds this AppImage to the applications menu, or takes it out.
#[tauri::command]
pub fn set_menu(add: bool) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    {
        let program = crate::desktop::appimage().ok_or("only the AppImage can do this")?;
        let menu = crate::desktop::Menu::new().map_err(|e| e.to_string())?;
        let done = if add {
            menu.add(&program)
        } else {
            menu.remove()
        };
        done.map_err(|e| format!("{}: {e}", menu.entry().display()))
    }
    #[cfg(target_os = "android")]
    {
        let _ = add;
        Err("there is no applications menu to change here".into())
    }
}

/// Takes note of files handed to the app, by a drop for instance, and tells the
/// user interface. It decides when to open them, so that nothing unsaved is lost
/// without asking.
pub fn receive(app: &AppHandle, files: Vec<FilePath>) {
    if files.is_empty() {
        return;
    }
    if let Ok(mut waiting) = app.state::<Jobs>().incoming.lock() {
        // The newest delivery replaces one that was never opened.
        *waiting = files;
    }
    let _ = app.emit("incoming", ());
}

/// How many files are waiting to be opened.
#[tauri::command]
pub fn waiting(jobs: State<Jobs>) -> Result<usize, String> {
    Ok(jobs.incoming.lock().map_err(|e| e.to_string())?.len())
}

/// Forgets the files that are waiting.
#[tauri::command]
pub fn dismiss_incoming(jobs: State<Jobs>) -> Result<(), String> {
    jobs.incoming.lock().map_err(|e| e.to_string())?.clear();
    Ok(())
}

/// Opens the files that are waiting.
#[tauri::command]
pub async fn open_incoming(app: AppHandle) -> Result<Option<Opened>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = std::mem::take(
            &mut *app
                .state::<Jobs>()
                .incoming
                .lock()
                .map_err(|e| e.to_string())?,
        );
        open_files(&app, files)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Takes in whatever other apps have shared since last asked (requirement F-4).
#[tauri::command]
pub async fn collect_shared(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = media::shared(&app)?
            .iter()
            .filter_map(|uri| uri.parse::<FilePath>().ok())
            .collect();
        receive(&app, files);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_elsewhere_are_made_safe() {
        let file = FilePath::Path("/pictures/holiday.final.jpg".into());
        assert_eq!(stem(&file, None), "holiday.final");
        assert_eq!(stem(&file, Some("IMG_2026 beach.HEIC")), "IMG_2026 beach");
        assert_eq!(stem(&file, Some("../../..hidden.png")), "hidden");
        assert_eq!(stem(&file, Some("50%\n.png")), "50--");
        assert_eq!(stem(&file, Some("")), "picture");
        let address = "content://media/external/images/media/42";
        assert_eq!(stem(&address.parse().unwrap(), None), "42");
    }
}
