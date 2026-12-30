#![windows_subsystem = "windows"]
mod canvas;
mod color;
mod counters;
mod device;
mod diagnostics;
mod editor;
mod engine;
mod external;
mod fan;
mod gfx;
mod import;
mod motion;
mod panorama;
mod protocol;
mod resident;
mod resident_ui;
mod skins;
mod stats;
mod sysinfo;
#[cfg(test)]
mod tests;
mod themes_v16;
mod thermal;
mod thermal_link;
mod ui_kit;
mod window;

// Resolve driver libraries in the actual Windows system directory only.
fn system_library(name: &str) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
    unsafe { Library::load_with_flags(name, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Into::into) }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if let Some(cmd) = args.next() {
        let cmd = cmd.to_string_lossy();
        if cmd == "--login" {
            if !matches!(resident::login(), Ok(true)) {
                return;
            }
            if window::run(true).is_err() {
                std::process::exit(1)
            }
            return;
        }
        if !matches!(
            &*cmd,
            "--bench"
                | "--stress"
                | "--frames"
                | "--probe"
                | "--identify"
                | "--preview"
                | "--sensor-test"
                | "--service-check"
                | "--resident-check"
                | "--motion"
                | "--eco"
                | "--hwinfo-dump"
        ) {
            std::process::exit(2)
        }
        let Some(dir) = args.next() else {
            std::process::exit(2)
        };
        if diagnostics::run(&cmd, std::path::Path::new(&dir)).is_err() {
            std::process::exit(1)
        }
    } else if let Err(e) = window::run(false) {
        window::alert(&e.to_string());
    }
}
