//! What differs between the systems about pictures.
//!
//! Writing a result over the original: on the desktop that is a file. On Android
//! it is an entry in the system's media library, which only the system can allow
//! an app to change: the Kotlin `MediaPlugin` asks the user, checks that the
//! entry holds the picture that was chosen, and writes it. The same plugin
//! receives pictures shared by other apps, shares results and looks up names.
use std::path::Path;

use tauri::{plugin::TauriPlugin, AppHandle, Wry};
use tauri_plugin_dialog::FilePath;

#[cfg(not(target_os = "android"))]
mod platform {
    use super::*;
    use std::{fs, io::Write, path::PathBuf};

    pub fn init() -> TauriPlugin<Wry> {
        tauri::plugin::Builder::new("media").build()
    }

    fn file(source: &FilePath) -> Result<PathBuf, String> {
        match source {
            FilePath::Path(path) => Ok(path.clone()),
            FilePath::Url(url) => url
                .to_file_path()
                .map_err(|()| "the original is not a file on this computer".into()),
        }
    }

    pub fn replace_problem(_: &AppHandle, source: &FilePath) -> Option<String> {
        file(source).err()
    }

    /// Replaces `target` by a copy of `result` in one step, so that a failure
    /// leaves the original as it was.
    pub fn overwrite(target: &Path, result: &Path, original: &Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", target.display());
        // Follow a link, and replace the file it points to.
        let target_file = fs::canonicalize(target).map_err(failed)?;
        if fs::read(&target_file).map_err(failed)? != fs::read(original).map_err(failed)? {
            return Err("the original has changed since it was chosen; nothing was written".into());
        }
        let folder = target_file.parent().ok_or("the original has no folder")?;
        let mut temporary = tempfile::Builder::new()
            .prefix(".eyerobot-")
            .suffix(".part")
            .tempfile_in(folder)
            .map_err(failed)?;
        let bytes = fs::read(result).map_err(failed)?;
        temporary.write_all(&bytes).map_err(failed)?;
        temporary.as_file().sync_all().map_err(failed)?;
        let permissions = fs::metadata(&target_file).map_err(failed)?.permissions();
        temporary
            .as_file()
            .set_permissions(permissions)
            .map_err(failed)?;
        temporary
            .persist(&target_file)
            .map_err(|e| failed(e.error))?;
        Ok(())
    }

    pub fn replace(
        _: &AppHandle,
        source: &FilePath,
        result: &Path,
        original: &Path,
    ) -> Result<(), String> {
        overwrite(&file(source)?, result, original)
    }

    /// Nothing is shared to a desktop app; files are dropped on it or named.
    pub fn shared(_: &AppHandle) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    pub fn share(_: &AppHandle, _: &Path, _: &str) -> Result<(), String> {
        Err("sharing is for the Android app".into())
    }

    /// There is no system decoder to use on the desktop.
    pub fn decode_heif(_: &AppHandle, _: &Path, _: &Path) -> Result<(), String> {
        Err("HEIC pictures are only supported in the Android app".into())
    }

    /// A desktop lets a program run in the background by itself.
    pub fn working(_: &AppHandle, _: &str, _: usize, _: usize) {}

    pub fn idle(_: &AppHandle, _: Option<&str>) {}

    /// A file's name is in its path.
    pub fn name(_: &AppHandle, _: &FilePath) -> Option<String> {
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::{symlink, PermissionsExt};

        #[test]
        fn replacing_keeps_permissions_and_follows_links() {
            let dir = tempfile::tempdir().unwrap();
            let [target, link, result, original] =
                ["a.png", "link.png", "result", "original"].map(|n| dir.path().join(n));
            fs::write(&target, "old").unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
            symlink(&target, &link).unwrap();
            fs::write(&result, "new").unwrap();
            fs::write(&original, "old").unwrap();

            overwrite(&link, &result, &original).unwrap();
            assert_eq!(fs::read_to_string(&target).unwrap(), "new");
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }

        #[test]
        fn an_original_that_changed_is_left_alone() {
            let dir = tempfile::tempdir().unwrap();
            let [target, result, original] =
                ["a.png", "result", "original"].map(|n| dir.path().join(n));
            fs::write(&target, "edited since").unwrap();
            fs::write(&result, "new").unwrap();
            fs::write(&original, "old").unwrap();
            assert!(overwrite(&target, &result, &original).is_err());
            assert_eq!(fs::read_to_string(&target).unwrap(), "edited since");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
        }
    }
}

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use serde::{Deserialize, Serialize};
    use tauri::{
        plugin::{Builder, PluginHandle},
        Manager,
    };

    struct Handle(PluginHandle<Wry>);

    pub fn init() -> TauriPlugin<Wry> {
        Builder::new("media")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("io.github.jwkunz.eyerobot", "MediaPlugin")?;
                app.manage(Handle(handle));
                Ok(())
            })
            .build()
    }

    #[derive(Serialize)]
    struct Target {
        uri: String,
    }

    #[derive(Deserialize)]
    struct Check {
        problem: Option<String>,
    }

    #[derive(Serialize)]
    struct Replace<'a> {
        uri: String,
        result: &'a Path,
        original: &'a Path,
    }

    #[derive(Deserialize)]
    struct Done {}

    #[derive(Serialize)]
    struct Empty {}

    #[derive(Deserialize)]
    struct Shared {
        uris: Vec<String>,
    }

    #[derive(Deserialize)]
    struct Name {
        name: Option<String>,
    }

    #[derive(Serialize)]
    struct Share<'a> {
        file: &'a Path,
        mime: &'a str,
    }

    /// The addresses of pictures other apps have shared since last asked.
    pub fn shared(app: &AppHandle) -> Result<Vec<String>, String> {
        app.state::<Handle>()
            .0
            .run_mobile_plugin::<Shared>("incoming", Empty {})
            .map(|answer| answer.uris)
            .map_err(|e| e.to_string())
    }

    /// Offers `file`, which must be in the cache's `share` folder, to other apps.
    pub fn share(app: &AppHandle, file: &Path, mime: &str) -> Result<(), String> {
        app.state::<Handle>()
            .0
            .run_mobile_plugin::<Done>("share", Share { file, mime })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[derive(Serialize)]
    struct Progress<'a> {
        text: &'a str,
        done: usize,
        total: usize,
    }

    #[derive(Serialize)]
    struct End<'a> {
        summary: Option<&'a str>,
    }

    #[derive(Serialize)]
    struct Convert<'a> {
        input: &'a Path,
        output: &'a Path,
    }

    /// Has the system's decoder turn the HEIC file `input` into the PNG `output`.
    pub fn decode_heif(app: &AppHandle, input: &Path, output: &Path) -> Result<(), String> {
        app.state::<Handle>()
            .0
            .run_mobile_plugin::<Done>("convert", Convert { input, output })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Starts the foreground service, or updates its notification. A failure
    /// only loses the notification, so it is not passed on.
    pub fn working(app: &AppHandle, text: &str, done: usize, total: usize) {
        let _ = app
            .state::<Handle>()
            .0
            .run_mobile_plugin::<Done>("working", Progress { text, done, total });
    }

    /// Ends the service. `summary` is announced if the app is out of sight.
    pub fn idle(app: &AppHandle, summary: Option<&str>) {
        let _ = app
            .state::<Handle>()
            .0
            .run_mobile_plugin::<Done>("idle", End { summary });
    }

    /// The file name behind an address, if its provider tells.
    pub fn name(app: &AppHandle, source: &FilePath) -> Option<String> {
        let request = Target { uri: uri(source) };
        app.state::<Handle>()
            .0
            .run_mobile_plugin::<Name>("name", request)
            .ok()?
            .name
    }

    fn uri(source: &FilePath) -> String {
        match source {
            FilePath::Url(url) => url.to_string(),
            FilePath::Path(path) => path.display().to_string(),
        }
    }

    pub fn replace_problem(app: &AppHandle, source: &FilePath) -> Option<String> {
        let request = Target { uri: uri(source) };
        match app
            .state::<Handle>()
            .0
            .run_mobile_plugin::<Check>("check", request)
        {
            Ok(check) => check.problem,
            Err(error) => Some(error.to_string()),
        }
    }

    pub fn replace(
        app: &AppHandle,
        source: &FilePath,
        result: &Path,
        original: &Path,
    ) -> Result<(), String> {
        let request = Replace {
            uri: uri(source),
            result,
            original,
        };
        app.state::<Handle>()
            .0
            .run_mobile_plugin::<Done>("replace", request)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

pub use platform::{
    decode_heif, idle, init, name, replace, replace_problem, share, shared, working,
};
