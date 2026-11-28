#[cfg(not(target_os = "android"))]
use std::path::PathBuf;

/// The folder the user was in. An AppImage starts the program in a folder inside
/// itself, and notes the real one in `OWD`; when it only unpacks itself and runs,
/// the shell's `PWD` still does.
#[cfg(not(target_os = "android"))]
fn users_folder() -> Option<PathBuf> {
    // Only if this program is the one inside an AppImage: the other variables are
    // inherited, and may describe some other AppImage that started it.
    eyerobot_app_lib::desktop::appimage()
        .and_then(|_| std::env::var_os("OWD").or_else(|| std::env::var_os("PWD")))
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
}

/// Adds the AppImage to the applications menu or removes it.
#[cfg(not(target_os = "android"))]
fn menu(add: bool) -> i32 {
    use eyerobot_app_lib::desktop::{appimage, Menu};
    let done = Menu::new().and_then(|menu| {
        if !add {
            menu.remove()?;
            return Ok(format!("removed {}", menu.entry().display()));
        }
        let program =
            appimage().ok_or_else(|| std::io::Error::other("only the AppImage can be added"))?;
        menu.add(&program)?;
        Ok(format!("added {}", menu.entry().display()))
    });
    match done {
        Ok(what) => {
            println!("{what}");
            0
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

#[cfg(not(target_os = "android"))]
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let first = arguments
        .first()
        .map(|a| a.to_string_lossy().into_owned())
        .unwrap_or_default();
    match first.as_str() {
        "--self-test" => std::process::exit(i32::from(!eyerobot_app_lib::self_test())),
        "--add-to-menu" => std::process::exit(menu(true)),
        "--remove-from-menu" => std::process::exit(menu(false)),
        _ => {}
    }
    // Names given to the app are pictures to open, as "Open with" does.
    let folder = users_folder().unwrap_or_default();
    let files: Vec<PathBuf> = arguments
        .iter()
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| folder.join(a))
        .filter(|path| path.exists())
        .collect();
    // Given a command, behave as the command-line tool and open no window. So too
    // with a word that is neither a command nor a file, to say it is unknown.
    let unknown = !first.is_empty() && !first.starts_with('-') && files.is_empty();
    if eyerobot_cli::is_command(&first) || unknown {
        // Relative file names mean the user's folder. The window needs the
        // folder the AppImage chose, so only the command moves.
        let _ = std::env::set_current_dir(&folder);
        std::process::exit(eyerobot_cli::run(std::env::args_os()));
    }
    eyerobot_app_lib::run_with(files)
}

#[cfg(target_os = "android")]
fn main() {
    eyerobot_app_lib::run()
}
