#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_win32;
mod dialogs;
mod encoding;
mod session;
mod tab;
mod text_ops;
mod win_util;

use std::path::PathBuf;

fn main() {
    // Enable Per-Monitor DPI Awareness v2 for razor-sharp text on Windows 11
    unsafe {
        let _ = windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }

    let cli_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    app_win32::run(cli_paths);
}
