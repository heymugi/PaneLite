#![windows_subsystem = "windows"]
mod audio;
mod canvas;
mod clip;
mod clip_format;
mod color;
mod counters;
mod daylight;
mod device;
mod diagnostics;
mod editor;
mod effects;
mod engine;
mod external;
mod fan;
mod gfx;
mod import;
mod layout;
mod morandi;
mod motion;
mod panorama;
mod protocol;
mod rain_glass;
mod resident;
mod resident_ui;
mod skins;
mod stats;
mod sunset_ebony;
mod sysinfo;
#[cfg(test)]
mod tests;
mod themes_v16;
mod thermal;
mod thermal_link;
mod touch;
mod touch_hid;
mod touch_ui;
mod transition;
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
                | "--tray-check"
                | "--stress"
                | "--frames"
                | "--probe"
                | "--touch-check"
                | "--touch-preview"
                | "--clip-bench"
                | "--pace"
                | "--identify"
                | "--preview"
                | "--sensor-test"
                | "--service-check"
                | "--resident-check"
                | "--motion"
                | "--effects-demo"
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
