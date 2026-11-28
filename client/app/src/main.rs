fn main() {
    if std::env::args().any(|arg| arg == "--self-test") {
        std::process::exit(i32::from(!eyerobot_app_lib::self_test()));
    }
    eyerobot_app_lib::run()
}
