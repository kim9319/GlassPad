use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{COLORREF, HWND};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, CreateFontW, DeleteObject, HFONT};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, GWL_EXSTYLE, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICONINFO, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED,
};

use crate::session::BackdropMode;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn is_system_dark_mode() -> bool {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = to_wide("AppsUseLightTheme");
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return true;
        }
        let mut data: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut kind: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if status == 0 {
            data == 0
        } else {
            true
        }
    }
}

pub fn set_titlebar_dark_mode(hwnd: HWND, dark_mode: bool) {
    let val: i32 = if dark_mode { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &val as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn set_window_backdrop(hwnd: HWND, backdrop: BackdropMode) {
    let val: i32 = match backdrop {
        BackdropMode::Acrylic => DWMSBT_TRANSIENTWINDOW,
        BackdropMode::Mica => DWMSBT_MAINWINDOW,
        BackdropMode::Clear | BackdropMode::Solid => DWMSBT_NONE,
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &val as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Applies Windows 11 dark/light theme to scrollbars on a child window (e.g. RichEdit)
/// via `uxtheme.dll!SetWindowTheme` with zero extra crate dependencies.
pub fn apply_scrollbar_theme(hwnd: HWND, dark_mode: bool) {
    type SetWindowThemeFn = unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32;
    unsafe {
        let dll = LoadLibraryW(to_wide("uxtheme.dll").as_ptr());
        if dll.is_null() {
            return;
        }
        if let Some(proc_addr) = GetProcAddress(dll, b"SetWindowTheme\0".as_ptr()) {
            let func: SetWindowThemeFn = std::mem::transmute(proc_addr);
            let theme = if dark_mode {
                to_wide("DarkMode_Explorer")
            } else {
                to_wide("Explorer")
            };
            let _ = func(hwnd, theme.as_ptr(), null());
        }
    }
}

/// Syncs Windows 11 native popup menus (`File`, `Edit`, `View`, `Backdrop`,
/// `Encoding`, and right-click context menus) with the app's Dark / Light theme
/// using `uxtheme.dll` ordinals 135 (`SetPreferredAppMode`) and 136 (`FlushMenuThemes`).
pub fn apply_menu_theme(dark_mode: bool) {
    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    unsafe {
        let dll = LoadLibraryW(to_wide("uxtheme.dll").as_ptr());
        if dll.is_null() {
            return;
        }
        if let Some(proc_addr) = GetProcAddress(dll, 135usize as *const u8) {
            let set_mode: SetPreferredAppModeFn = std::mem::transmute(proc_addr);
            let _ = set_mode(if dark_mode { FORCE_DARK } else { FORCE_LIGHT });
        }
        if let Some(proc_addr) = GetProcAddress(dll, 136usize as *const u8) {
            let flush: FlushMenuThemesFn = std::mem::transmute(proc_addr);
            flush();
        }
    }
}

pub fn set_window_opacity(hwnd: HWND, opacity: f32, is_solid: bool) {
    let clamped = if is_solid { 1.0 } else { opacity.clamp(0.25, 1.0) };
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if clamped >= 0.995 {
            if (ex_style & (WS_EX_LAYERED as isize)) != 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !(WS_EX_LAYERED as isize));
            }
        } else {
            if (ex_style & (WS_EX_LAYERED as isize)) == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | (WS_EX_LAYERED as isize));
            }
            let alpha = (clamped * 255.0).round() as u8;
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }
    }
}

pub fn set_window_always_on_top(hwnd: HWND, on_top: bool) {
    unsafe {
        SetWindowPos(
            hwnd,
            if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn create_ui_font(face: &str, pt_size: f32, dpi: u32, bold: bool) -> HFONT {
    let height = -((pt_size * dpi as f32 / 72.0).round() as i32);
    let face_w = to_wide(face);
    let weight = if bold { 600 } else { 400 };
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0,
            0,
            5, // CLEARTYPE_QUALITY
            0,
            face_w.as_ptr(),
        )
    }
}

/// Loads the embedded high-DPI GlassPad icon resource from the `.exe`,
/// falling back to a procedural 32x32 icon if the resource isn't present.
pub fn create_app_icon() -> HICON {
    unsafe {
        let hinst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        let icon = windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW(
            hinst,
            1usize as *const u16,
        );
        if !icon.is_null() {
            return icon;
        }
    }
    let size = 32usize;
    let mut bgra = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let in_page = (4..=27).contains(&x) && (3..=28).contains(&y);
            if !in_page {
                continue;
            }
            let dx = if x < 8 { 8 - x } else if x > 23 { x - 23 } else { 0 };
            let dy = if y < 7 { 7 - y } else if y > 24 { y - 24 } else { 0 };
            if dx * dx + dy * dy > 16 {
                continue;
            }
            let (r, g, b, a) = if y <= 8 {
                (56u8, 152u8, 246u8, 255u8)
            } else if (y == 13 || y == 18 || y == 23) && (8..=23).contains(&x) {
                (96, 165, 250, 255)
            } else {
                let tint = (y as f32 / size as f32 * 18.0) as u8;
                (238u8.saturating_sub(tint), 245u8.saturating_sub(tint), 255, 255)
            };
            let (r, g, b, a) = if x == 4 || x == 27 || y == 3 || y == 28 {
                (44, 120, 212, 255)
            } else {
                (r, g, b, a)
            };
            bgra[idx] = b;
            bgra[idx + 1] = g;
            bgra[idx + 2] = r;
            bgra[idx + 3] = a;
        }
    }
    let mask = vec![0u8; size * size / 8];
    unsafe {
        let hbm_color = CreateBitmap(size as i32, size as i32, 1, 32, bgra.as_ptr() as *const _);
        let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, mask.as_ptr() as *const _);
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(hbm_color);
        DeleteObject(hbm_mask);
        icon
    }
}
