#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod app_win32;
#[cfg(target_os = "windows")]
mod dialogs;
#[cfg(target_os = "windows")]
mod win_util;

#[cfg(target_os = "linux")]
mod app_gtk;

mod encoding;
mod session;
mod tab;
mod text_ops;

use std::path::PathBuf;

fn main() {
    let cli_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    #[cfg(target_os = "windows")]
    {
        // Enable Per-Monitor DPI Awareness v2 for razor-sharp text on Windows 11
        unsafe {
            let _ = windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
        app_win32::run(cli_paths);
    }

    #[cfg(target_os = "linux")]
    {
        app_gtk::run(cli_paths);
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = cli_paths;
        eprintln!("GlassPad native frontend is currently supported on Windows and Linux.");
    }
}
