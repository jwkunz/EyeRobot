//! The entry in the desktop's applications menu. An AppImage is only a file; with
//! this entry the desktop lists EyeRobot among its applications and offers it
//! under "Open with" for pictures (requirement F-5).
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const ID: &str = "io.github.jwkunz.eyerobot";
const ICON: &[u8] = include_bytes!("../icons/icon.png");

/// The AppImage this program was started from, if it was.
pub fn appimage() -> Option<PathBuf> {
    // The variables are inherited, so check that they describe this program.
    let dir = env::var_os("APPDIR")?;
    if !env::current_exe().is_ok_and(|exe| exe.starts_with(dir)) {
        return None;
    }
    env::var_os("APPIMAGE").map(PathBuf::from)
}

/// Where a user's own desktop entries and icons live.
fn data_home() -> io::Result<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))
        .ok_or_else(|| io::Error::other("there is no home folder"))
}

pub struct Menu {
    entry: PathBuf,
    icon: PathBuf,
}

/// A program path as the `Exec` key of a desktop entry takes it: quoted, with
/// the characters that mean something inside quotes escaped, then escaped again
/// as every value in the file is.
fn exec(program: &str) -> String {
    let mut quoted = String::from("\"");
    for c in program.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

impl Menu {
    pub fn new() -> io::Result<Menu> {
        Ok(Menu::within(&data_home()?))
    }

    fn within(data: &Path) -> Menu {
        Menu {
            entry: data.join(format!("applications/{ID}.desktop")),
            icon: data.join(format!("icons/hicolor/512x512/apps/{ID}.png")),
        }
    }

    pub fn entry(&self) -> &Path {
        &self.entry
    }

    fn text(&self, program: &Path) -> io::Result<String> {
        // The format allows a doubled "%", but GNOME then fails to find the
        // program and shows no entry.
        let path = program
            .to_str()
            .filter(|p| !p.contains(['\n', '\r', '%']))
            .ok_or_else(|| {
                io::Error::other(
                    "the menu cannot start a program whose path holds \"%\" or a line break; \
                     rename or move the AppImage",
                )
            })?;
        Ok(format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=EyeRobot\n\
             Comment=Enhance pictures with Real-ESRGAN, on this computer\n\
             Exec={} %F\n\
             Icon={ID}\n\
             Terminal=false\n\
             Categories=Graphics;Photography;\n\
             MimeType=image/png;image/jpeg;image/webp;\n\
             StartupWMClass=eyerobot-app\n",
            exec(path)
        ))
    }

    /// Whether the menu already starts exactly this program.
    pub fn holds(&self, program: &Path) -> bool {
        self.text(program)
            .is_ok_and(|text| fs::read_to_string(&self.entry).is_ok_and(|now| now == text))
    }

    /// Adds EyeRobot to the menu, or points its entry at `program`.
    pub fn add(&self, program: &Path) -> io::Result<()> {
        let text = self.text(program)?;
        for (path, contents) in [(&self.icon, ICON), (&self.entry, text.as_bytes())] {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(path, contents)?;
        }
        self.refresh();
        Ok(())
    }

    pub fn remove(&self) -> io::Result<()> {
        for path in [&self.entry, &self.icon] {
            match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        self.refresh();
        Ok(())
    }

    /// Asks the desktop to notice. It does without this too, only later.
    fn refresh(&self) {
        if let Some(folder) = self.entry.parent() {
            let _ = Command::new("update-desktop-database").arg(folder).status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awkward_paths_are_escaped() {
        assert_eq!(exec("/a b/E.AppImage"), r#""/a b/E.AppImage""#);
        assert_eq!(exec("/it's/$x"), r#""/it's/\\$x""#);
        assert_eq!(exec(r#"/"q"\`"#), r#""/\\"q\\"\\\\\\`""#);
    }

    #[test]
    fn the_entry_comes_and_goes() {
        let data = tempfile::tempdir().unwrap();
        let menu = Menu::within(data.path());
        let program = Path::new("/home/someone/My Apps/eyerobot.AppImage");
        assert!(!menu.holds(program));
        menu.add(program).unwrap();
        assert!(menu.holds(program));
        // A newer download elsewhere is not what the menu starts.
        assert!(!menu.holds(Path::new("/tmp/newer.AppImage")));
        let text = fs::read_to_string(menu.entry()).unwrap();
        assert!(text.contains("Exec=\"/home/someone/My Apps/eyerobot.AppImage\" %F\n"));
        assert!(text.contains("MimeType=image/png;image/jpeg;image/webp;\n"));
        // The desktop's own checker, where it is installed.
        if let Ok(check) = Command::new("desktop-file-validate")
            .arg(menu.entry())
            .output()
        {
            assert!(
                check.status.success(),
                "{}",
                String::from_utf8_lossy(&check.stdout)
            );
        }
        assert!(menu.add(Path::new("/tmp/100%.AppImage")).is_err());
        menu.remove().unwrap();
        menu.remove().unwrap();
        assert!(!menu.entry().exists() && !menu.icon.exists());
    }
}
