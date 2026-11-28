/// An AppImage starts the program in a folder inside itself. Go back to where the
/// user actually was, so that relative file names work. The AppImage notes that
/// in `OWD`; when it only unpacks itself and runs, the shell's `PWD` still does.
#[cfg(not(target_os = "android"))]
fn return_to_the_users_folder() {
    // Only if this program is the one inside an AppImage: these variables are
    // inherited, and may describe some other AppImage that started it.
    let inside = std::env::var_os("APPDIR")
        .is_some_and(|dir| std::env::current_exe().is_ok_and(|exe| exe.starts_with(dir)));
    if inside {
        if let Some(folder) = std::env::var_os("OWD").or_else(|| std::env::var_os("PWD")) {
            // If it has gone, absolute paths still work.
            let _ = std::env::set_current_dir(folder);
        }
    }
}

fn main() {
    let first = std::env::args().nth(1).unwrap_or_default();
    // Given a command, behave as the command-line tool and open no window.
    #[cfg(not(target_os = "android"))]
    if eyerobot_cli::is_command(&first) {
        return_to_the_users_folder();
        std::process::exit(eyerobot_cli::run(std::env::args_os()));
    }
    if first == "--self-test" {
        std::process::exit(i32::from(!eyerobot_app_lib::self_test()));
    }
    eyerobot_app_lib::run()
}
