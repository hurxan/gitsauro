// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Git runs this executable as GIT_ASKPASS to ask for credentials.
    if let Some(code) = gitsauro_lib::askpass::helper_main() {
        std::process::exit(code);
    }
    gitsauro_lib::run()
}
