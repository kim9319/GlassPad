use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, MessageBoxW, PostMessageW, RegisterClassW,
    SendMessageW, SetWindowPos, ShowWindow, TranslateMessage, BM_CLICK, BN_CLICKED,
    BS_DEFPUSHBUTTON, BS_PUSHBUTTON, ES_AUTOHSCROLL, ES_NUMBER, HWND_TOP, IDYES, MB_ICONWARNING,
    MB_YESNOCANCEL, MSG, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_SETFONT, WNDCLASSW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::win_util::{from_wide_slice, rgb, set_titlebar_dark_mode, to_wide};

fn build_filter_utf16(pairs: &[(&str, &str)]) -> Vec<u16> {
    let mut out = Vec::new();
    for (name, pattern) in pairs {
        out.extend(name.encode_utf16());
        out.push(0);
        out.extend(pattern.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

pub fn show_open_file_dialog(owner: HWND) -> Vec<PathBuf> {
    let filter = build_filter_utf16(&[
        (
            "Text files (*.txt;*.md;*.rs;*.toml;*.json;*.log)",
            "*.txt;*.md;*.rs;*.toml;*.json;*.yaml;*.yml;*.log;*.csv;*.ini;*.cfg;*.xml;*.html;*.css;*.js;*.ts;*.py",
        ),
        ("All files (*.*)", "*.*"),
    ]);
    let mut file_buf = vec![0u16; 32768];

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.Flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY;

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Vec::new();
    }

    // Parse single-file or multi-file double-null-terminated result
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0usize;
    while start < file_buf.len() {
        let len = file_buf[start..].iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            break;
        }
        parts.push(String::from_utf16_lossy(&file_buf[start..start + len]));
        start += len + 1;
    }

    if parts.is_empty() {
        Vec::new()
    } else if parts.len() == 1 {
        vec![PathBuf::from(&parts[0])]
    } else {
        let dir = Path::new(&parts[0]);
        parts[1..].iter().map(|name| dir.join(name)).collect()
    }
}

pub fn show_save_file_dialog(owner: HWND, suggested_name: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
    let filter = build_filter_utf16(&[("Text files (*.txt)", "*.txt"), ("All files (*.*)", "*.*")]);
    let def_ext = to_wide("txt");
    let mut file_buf = vec![0u16; 4096];
    let suggested_w: Vec<u16> = suggested_name.encode_utf16().collect();
    let copy_len = suggested_w.len().min(file_buf.len() - 1);
    file_buf[..copy_len].copy_from_slice(&suggested_w[..copy_len]);

    let init_dir_w = initial_dir.map(|d| to_wide(&d.to_string_lossy()));

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrDefExt = def_ext.as_ptr();
    if let Some(ref d) = init_dir_w {
        ofn.lpstrInitialDir = d.as_ptr();
    }
    ofn.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT;

    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        None
    } else {
        Some(PathBuf::from(from_wide_slice(&file_buf)))
    }
}

pub enum SavePromptResult {
    Save,
    DontSave,
    Cancel,
}

pub fn prompt_save_changes(owner: HWND, title: &str) -> SavePromptResult {
    let text = to_wide(&format!("Do you want to save changes to \"{title}\"?"));
    let caption = to_wide("Rust Notepad");
    let res = unsafe { MessageBoxW(owner, text.as_ptr(), caption.as_ptr(), MB_YESNOCANCEL | MB_ICONWARNING) };
    match res {
        IDYES => SavePromptResult::Save,
        windows_sys::Win32::UI::WindowsAndMessaging::IDNO => SavePromptResult::DontSave,
        _ => SavePromptResult::Cancel,
    }
}

// ---------- Lightweight Modal Go-to-Line Dialog ----------

struct GoToState {
    edit: HWND,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    bg_color: u32,
    edit_bg_color: u32,
    text_color: u32,
    result: Option<usize>,
    done: bool,
}

unsafe extern "system" fn goto_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *mut GoToState;

    match msg {
        windows_sys::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows_sys::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN
            if !ptr.is_null() =>
        {
            let state = &*ptr;
            let hdc = wparam as HDC;
            SetTextColor(hdc, state.text_color);
            SetBkColor(hdc, state.bg_color);
            return state.bg_brush as LRESULT;
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT if !ptr.is_null() => {
            let state = &*ptr;
            let hdc = wparam as HDC;
            SetTextColor(hdc, state.text_color);
            SetBkColor(hdc, state.edit_bg_color);
            return state.edit_brush as LRESULT;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if code == BN_CLICKED && !ptr.is_null() {
                let state = &mut *ptr;
                if id == 1 {
                    let len = GetWindowTextLengthW(state.edit);
                    let mut buf = vec![0u16; (len + 1) as usize];
                    GetWindowTextW(state.edit, buf.as_mut_ptr(), buf.len() as i32);
                    if let Ok(n) = from_wide_slice(&buf).trim().parse::<usize>() {
                        state.result = Some(n);
                    }
                    state.done = true;
                    DestroyWindow(hwnd);
                } else if id == 2 {
                    state.done = true;
                    DestroyWindow(hwnd);
                }
                return 0;
            }
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                (*ptr).done = true;
            }
            DestroyWindow(hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn show_goto_line_dialog(
    owner: HWND,
    current_line: usize,
    max_lines: usize,
    font: HFONT,
    dpi: u32,
    dark_mode: bool,
) -> Option<usize> {
    let scale = |v: i32| ((v as f32) * (dpi as f32 / 96.0)).round() as i32;
    let class_name = to_wide("RustNotepadGoToClass");
    let hinst = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()) };

    let (bg_color, edit_bg_color, text_color) = if dark_mode {
        (rgb(24, 27, 34), rgb(18, 20, 26), rgb(242, 245, 250))
    } else {
        (rgb(246, 248, 252), rgb(255, 255, 255), rgb(20, 24, 31))
    };

    unsafe {
        let bg_brush = CreateSolidBrush(bg_color);
        let edit_brush = CreateSolidBrush(edit_bg_color);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(goto_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW(
                null_mut(),
                windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
            ),
            hbrBackground: bg_brush,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let mut owner_rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetWindowRect(owner, &mut owner_rect);
        let w = scale(290);
        let h = scale(140);
        let x = owner_rect.left + ((owner_rect.right - owner_rect.left) - w) / 2;
        let y = owner_rect.top + ((owner_rect.bottom - owner_rect.top) - h) / 2;

        let title = to_wide("Go to Line");
        let dlg = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            hinst,
            null(),
        );
        if dlg.is_null() {
            return None;
        }

        let static_cls = to_wide("STATIC");
        let label_txt = to_wide(&format!("Line number (1–{max_lines}):"));
        let lbl = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            label_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            scale(14),
            scale(12),
            scale(250),
            scale(20),
            dlg,
            null_mut(),
            hinst,
            null(),
        );
        SendMessageW(lbl, WM_SETFONT, font as WPARAM, 1);

        let edit_cls = to_wide("EDIT");
        let init_txt = to_wide(&current_line.to_string());
        let edit = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            init_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | (ES_AUTOHSCROLL as u32) | (ES_NUMBER as u32),
            scale(14),
            scale(36),
            scale(246),
            scale(24),
            dlg,
            100 as _,
            hinst,
            null(),
        );
        SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(edit, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);

        let btn_cls = to_wide("BUTTON");
        let ok_txt = to_wide("Go to");
        let ok_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            ok_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            scale(100),
            scale(70),
            scale(76),
            scale(26),
            dlg,
            1 as _,
            hinst,
            null(),
        );
        SendMessageW(ok_btn, WM_SETFONT, font as WPARAM, 1);

        let cancel_txt = to_wide("Cancel");
        let cancel_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            cancel_txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
            scale(184),
            scale(70),
            scale(76),
            scale(26),
            dlg,
            2 as _,
            hinst,
            null(),
        );
        SendMessageW(cancel_btn, WM_SETFONT, font as WPARAM, 1);

        let mut state = GoToState {
            edit,
            bg_brush,
            edit_brush,
            bg_color,
            edit_bg_color,
            text_color,
            result: None,
            done: false,
        };
        set_titlebar_dark_mode(dlg, dark_mode);
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            dlg,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            &mut state as *mut GoToState as isize,
        );

        EnableWindow(owner, 0);
        ShowWindow(dlg, SW_SHOW);
        SetWindowPos(dlg, HWND_TOP, 0, 0, 0, 0, 0x0001 | 0x0002);
        SetFocus(edit);

        let mut msg: MSG = std::mem::zeroed();
        while !state.done && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == windows_sys::Win32::UI::WindowsAndMessaging::WM_KEYDOWN {
                if msg.wParam == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RETURN as usize
                {
                    PostMessageW(ok_btn, BM_CLICK, 0, 0);
                    continue;
                } else if msg.wParam
                    == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE as usize
                {
                    PostMessageW(dlg, WM_CLOSE, 0, 0);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        EnableWindow(owner, 1);
        SetFocus(owner);
        DeleteObject(bg_brush);
        DeleteObject(edit_brush);
        state.result
    }
}
