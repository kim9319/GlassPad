use std::path::PathBuf;
use std::ptr::{null, null_mut};

use chrono::Local;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, InvalidateRect, LineTo,
    MoveToEx, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, DT_CENTER, DT_LEFT,
    DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER, HBRUSH, HDC, HFONT, NULL_PEN, PAINTSTRUCT,
    PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::UI::Controls::{
    EM_CANUNDO, EM_EMPTYUNDOBUFFER, EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_LINEINDEX,
    EM_POSFROMCHAR, EM_SCROLLCARET, EM_UNDO, NMHDR,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F11, VK_F3, VK_F5, VK_MENU, VK_RETURN,
    VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClientRect, GetMessageW, GetWindowTextLengthW, GetWindowTextW, KillTimer,
    LoadCursorW, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetTimer, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TrackPopupMenu, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
    ES_MULTILINE, ES_NOHIDESEL, ES_WANTRETURN, GWLP_USERDATA, IDC_ARROW, MF_CHECKED, MF_GRAYED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SW_HIDE, SW_SHOW, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, WM_ACTIVATE, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_DROPFILES, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_SETFONT,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
    WS_HSCROLL, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::dialogs::{
    prompt_save_changes, show_goto_line_dialog, show_open_file_dialog, show_save_file_dialog,
    SavePromptResult,
};
use crate::encoding::{decode_bytes, encode_text, LineEnding, TextEncoding};
use crate::session::{
    load_session, save_session, AppSettings, BackdropMode, SavedTab, SessionData, ThemePreference,
    DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MAX_OPACITY, MIN_FONT_SIZE, MIN_OPACITY,
};
use crate::tab::DocumentTab;
use crate::text_ops::{
    char_index_of_line, char_to_byte_index, char_to_utf16_index, find_all_matches,
    find_all_matches_regex, line_col_at_char, line_count, line_leading_indent,
    plan_duplicate_lines, plan_move_lines_down, plan_move_lines_up, replace_all_matches,
    replace_all_matches_regex, utf16_to_char_index, word_and_char_counts,
};
use crate::win_util::{
    apply_menu_theme, apply_scrollbar_theme, create_app_icon, create_ui_font, from_wide_slice,
    is_system_dark_mode, rgb, set_titlebar_dark_mode, set_window_always_on_top,
    set_window_backdrop, set_window_opacity, to_wide,
};

// Standard Win32 RichEdit 4.1 (Msftedit.dll) ABI structs & messages
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(non_snake_case)]
struct CHARRANGE {
    cpMin: i32,
    cpMax: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(non_snake_case)]
struct CHARFORMAT2W {
    cbSize: u32,
    dwMask: u32,
    dwEffects: u32,
    yHeight: i32,
    yOffset: i32,
    crTextColor: COLORREF,
    bCharSet: u8,
    bPitchAndFamily: u8,
    szFaceName: [u16; 32],
    wWeight: u16,
    sSpacing: i16,
    crBackColor: COLORREF,
    lcid: u32,
    dwReserved: u32,
    sStyle: i16,
    wKerning: u16,
    bUnderlineType: u8,
    bAnimation: u8,
    bRevAuthor: u8,
    bUnderlineColor: u8,
}

const CFM_SIZE: u32 = 0x8000_0000;
const CFM_COLOR: u32 = 0x4000_0000;
const CFM_FACE: u32 = 0x2000_0000;
const SCF_DEFAULT: u32 = 0x0000;
const SCF_ALL: u32 = 0x0004;
const EM_SETRECT_MSG: u32 = 0x00B3;
const EM_REPLACESEL_MSG: u32 = 0x00C2;
const EM_EXGETSEL: u32 = 0x0400 + 52;
const EM_EXLIMITTEXT: u32 = 0x0400 + 53;
const EM_EXSETSEL: u32 = 0x0400 + 55;
const EM_GETEVENTMASK: u32 = 0x0400 + 59;
const EM_SETBKGNDCOLOR: u32 = 0x0400 + 67;
const EM_SETCHARFORMAT: u32 = 0x0400 + 68;
const EM_SETEVENTMASK: u32 = 0x0400 + 69;
const EM_SETTARGETDEVICE: u32 = 0x0400 + 72;
const EM_REDO: u32 = 0x0400 + 84;
const EM_CANREDO: u32 = 0x0400 + 85;
const EM_SETZOOM: u32 = 0x0400 + 225;
const ENM_CHANGE: u32 = 0x0000_0001;
const ENM_SCROLL: u32 = 0x0000_0004;
const ENM_SELCHANGE: u32 = 0x0008_0000;
const EN_SELCHANGE: u32 = 0x0702;
const EN_VSCROLL_CODE: u32 = 0x0602;
const WM_CUT_MSG: u32 = 0x0300;
const WM_COPY_MSG: u32 = 0x0301;
const WM_PASTE_MSG: u32 = 0x0302;
const WM_CLEAR_MSG: u32 = 0x0303;
const WM_MOUSELEAVE: u32 = 0x02A3;

// Child IDs
const IDC_GUTTER: usize = 1007;
const IDC_EDITOR: usize = 1008;
const IDC_FIND_EDIT: usize = 1101;
const IDC_REP_EDIT: usize = 1108;

// Popup menu command IDs
const IDM_FILE_NEW: usize = 2001;
const IDM_FILE_OPEN: usize = 2002;
const IDM_FILE_SAVE: usize = 2003;
const IDM_FILE_SAVE_AS: usize = 2004;
const IDM_FILE_CLOSE_TAB: usize = 2005;
const IDM_FILE_EXIT: usize = 2006;
const IDM_FILE_RECENT_CLEAR: usize = 2009;
const IDM_FILE_RECENT_BASE: usize = 2100;

const IDM_EDIT_UNDO: usize = 2201;
const IDM_EDIT_REDO: usize = 2202;
const IDM_EDIT_CUT: usize = 2203;
const IDM_EDIT_COPY: usize = 2204;
const IDM_EDIT_PASTE: usize = 2205;
const IDM_EDIT_DELETE: usize = 2206;
const IDM_EDIT_SELECT_ALL: usize = 2207;
const IDM_EDIT_FIND: usize = 2208;
const IDM_EDIT_REPLACE: usize = 2209;
const IDM_EDIT_GOTO: usize = 2210;
const IDM_EDIT_TIMEDATE: usize = 2211;
const IDM_EDIT_DUP_LINE: usize = 2212;
const IDM_EDIT_MOVE_UP: usize = 2213;
const IDM_EDIT_MOVE_DOWN: usize = 2214;

const IDM_VIEW_ZOOM_IN: usize = 2301;
const IDM_VIEW_ZOOM_OUT: usize = 2302;
const IDM_VIEW_ZOOM_RESET: usize = 2303;
const IDM_VIEW_WRAP: usize = 2304;
const IDM_VIEW_LINE_NUMS: usize = 2305;
const IDM_VIEW_STATUS_BAR: usize = 2306;
const IDM_VIEW_ALWAYS_ON_TOP: usize = 2307;
const IDM_VIEW_FONT_MONO: usize = 2308;
const IDM_VIEW_FONT_SANS: usize = 2309;
const IDM_VIEW_THEME_SYS: usize = 2310;
const IDM_VIEW_THEME_DARK: usize = 2311;
const IDM_VIEW_THEME_LIGHT: usize = 2312;
const IDM_VIEW_AUTO_INDENT: usize = 2313;
const IDM_VIEW_MINI_MODE: usize = 2314;

// Timers
const TIMER_SAVE_SESSION: usize = 1;
const TIMER_CLEAR_TOAST: usize = 2;
const TIMER_CHECK_FILES: usize = 3;

/// Exact color palette matching the first sleek egui/eframe version.
#[derive(Clone, Copy)]
struct Palette {
    editor_bg: COLORREF,
    chrome_bg: COLORREF,
    card_bg: COLORREF,
    card_border: COLORREF,
    hover_bg: COLORREF,
    divider: COLORREF,
    gutter_bg: COLORREF,
    gutter_text: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    accent: COLORREF,
    accent_soft: COLORREF,
    close_hover_bg: COLORREF,
    slider_track: COLORREF,
    danger_text: COLORREF,
}

impl Palette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                editor_bg: rgb(18, 20, 26),       // #12141a
                chrome_bg: rgb(24, 27, 34),       // #181b22
                card_bg: rgb(32, 36, 46),         // #20242e
                card_border: rgb(52, 58, 72),
                hover_bg: rgb(46, 51, 64),
                divider: rgb(40, 45, 56),
                gutter_bg: rgb(15, 17, 22),
                gutter_text: rgb(138, 148, 166),
                text: rgb(242, 245, 250),         // #f2f5fa
                muted: rgb(168, 178, 194),        // #a8b2c2
                accent: rgb(96, 178, 255),        // #60b2ff
                accent_soft: rgb(36, 62, 92),
                close_hover_bg: rgb(140, 52, 58),
                slider_track: rgb(54, 60, 74),
                danger_text: rgb(240, 128, 128),
            }
        } else {
            Self {
                editor_bg: rgb(250, 252, 255),    // #fafcff
                chrome_bg: rgb(236, 240, 247),    // #ecf0f7
                card_bg: rgb(246, 248, 252),      // #f6f8fc
                card_border: rgb(206, 214, 226),
                hover_bg: rgb(218, 225, 236),
                divider: rgb(212, 219, 230),
                gutter_bg: rgb(232, 237, 245),
                gutter_text: rgb(98, 108, 125),
                text: rgb(20, 24, 31),            // #14181f
                muted: rgb(80, 90, 106),          // #505a6a
                accent: rgb(0, 103, 192),         // #0067c0
                accent_soft: rgb(210, 229, 248),
                close_hover_bg: rgb(225, 192, 195),
                slider_track: rgb(198, 206, 218),
                danger_text: rgb(190, 48, 48),
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitZone {
    MenuFile,
    MenuEdit,
    MenuView,
    BackdropBtn,
    OpacitySlider,
    PinBtn,
    Tab(usize),
    TabClose(usize),
    NewTabBtn,
    FindToggleReplace,
    FindCase,
    FindWord,
    FindRegex,
    FindPrev,
    FindNext,
    FindClose,
    RepOne,
    RepAll,
    BannerReload,
    BannerIgnore,
    MiniExit,
    StatusZoom,
    StatusEol,
    StatusEnc,
    StatusPin,
}

#[derive(Clone, Copy)]
struct HitRect {
    zone: HitZone,
    rect: RECT,
}

fn pt_in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn fill_round_rect(
    hdc: HDC,
    r: RECT,
    radius: i32,
    fill: COLORREF,
    border: Option<COLORREF>,
) {
    unsafe {
        let brush = CreateSolidBrush(fill);
        let old_brush = SelectObject(hdc, brush);
        let pen = match border {
            Some(c) => CreatePen(PS_SOLID as i32, 1, c),
            None => windows_sys::Win32::Graphics::Gdi::GetStockObject(NULL_PEN as i32),
        };
        let old_pen = SelectObject(hdc, pen);
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        if border.is_some() {
            DeleteObject(pen);
        }
        DeleteObject(brush);
    }
}

fn draw_text_rect(
    hdc: HDC,
    text: &str,
    mut r: RECT,
    color: COLORREF,
    font: HFONT,
    flags: u32,
) {
    unsafe {
        SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        let w = to_wide(text);
        DrawTextW(hdc, w.as_ptr(), -1, &mut r, flags | DT_SINGLELINE);
    }
}

struct AppState {
    hwnd: HWND,
    gutter: HWND,
    editor: HWND,
    find_edit: HWND,
    rep_edit: HWND,

    ui_font: HFONT,
    ui_font_bold: HFONT,
    ui_font_small: HFONT,
    editor_font: HFONT,
    card_edit_brush: HBRUSH,

    dpi: u32,
    settings: AppSettings,
    tabs: Vec<DocumentTab>,
    active_tab: usize,
    next_untitled_num: usize,

    find_open: bool,
    replace_open: bool,
    match_case: bool,
    whole_word: bool,
    use_regex: bool,
    find_count_text: String,
    find_no_results: bool,

    mini_mode: bool,
    pre_mini_pin: bool,

    hover_zone: Option<HitZone>,
    tracking_mouse: bool,
    dragging_opacity: bool,
    slider_rect: RECT,
    hit_rects: Vec<HitRect>,

    toast_msg: Option<String>,
    suppress_change: bool,
    dark_mode: bool,
    palette: Palette,
}

impl AppState {
    fn scale(&self, v: i32) -> i32 {
        ((v as f32) * (self.dpi as f32 / 96.0)).round() as i32
    }

    fn editor_font_face(&self) -> &'static str {
        if self.settings.proportional_font {
            "Segoe UI"
        } else {
            "Cascadia Mono"
        }
    }

    fn get_editor_text(&self) -> String {
        unsafe {
            let len = GetWindowTextLengthW(self.editor);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(self.editor, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..copied as usize])
                .replace("\r\n", "\n")
                .replace('\r', "\n")
        }
    }

    fn set_editor_text(&mut self, text: &str) {
        self.suppress_change = true;
        let win_text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        let wide = to_wide(&win_text);
        unsafe {
            SetWindowTextW(self.editor, wide.as_ptr());
            SendMessageW(self.editor, EM_EMPTYUNDOBUFFER, 0, 0);
        }
        self.apply_editor_format();
        self.suppress_change = false;
    }

    fn get_editor_selection_utf16(&self) -> (usize, usize) {
        let mut cr = CHARRANGE { cpMin: 0, cpMax: 0 };
        unsafe {
            SendMessageW(
                self.editor,
                EM_EXGETSEL,
                0,
                &mut cr as *mut CHARRANGE as LPARAM,
            );
        }
        (cr.cpMin.max(0) as usize, cr.cpMax.max(0) as usize)
    }

    fn set_editor_selection_utf16(&self, start: usize, end: usize) {
        let cr = CHARRANGE {
            cpMin: start as i32,
            cpMax: end as i32,
        };
        unsafe {
            SendMessageW(
                self.editor,
                EM_EXSETSEL,
                0,
                &cr as *const CHARRANGE as LPARAM,
            );
            SendMessageW(self.editor, EM_SCROLLCARET, 0, 0);
        }
    }

    fn get_edit_text(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            from_wide_slice(&buf)
        }
    }

    fn apply_editor_format(&mut self) {
        unsafe {
            let face = self.editor_font_face();
            let mut cf: CHARFORMAT2W = std::mem::zeroed();
            cf.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
            cf.dwMask = CFM_FACE | CFM_SIZE | CFM_COLOR;
            cf.yHeight = (self.settings.font_size * 20.0).round() as i32;
            cf.crTextColor = self.palette.text;
            let face_w: Vec<u16> = face.encode_utf16().collect();
            let n = face_w.len().min(cf.szFaceName.len() - 1);
            cf.szFaceName[..n].copy_from_slice(&face_w[..n]);

            SendMessageW(
                self.editor,
                EM_SETCHARFORMAT,
                SCF_DEFAULT as WPARAM,
                &cf as *const CHARFORMAT2W as LPARAM,
            );
            SendMessageW(
                self.editor,
                EM_SETCHARFORMAT,
                SCF_ALL as WPARAM,
                &cf as *const CHARFORMAT2W as LPARAM,
            );
            SendMessageW(
                self.editor,
                EM_SETBKGNDCOLOR,
                0,
                self.palette.editor_bg as LPARAM,
            );
            SendMessageW(self.editor, EM_SETZOOM, 0, 0);

            if !self.editor_font.is_null() {
                DeleteObject(self.editor_font);
            }
            self.editor_font = create_ui_font(face, self.settings.font_size, self.dpi, false);
            InvalidateRect(self.gutter, null(), 1);
        }
    }

    fn apply_editor_padding(&self) {
        unsafe {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(self.editor, &mut rc);
            let pad = RECT {
                left: self.scale(14),
                top: self.scale(10),
                right: (rc.right - self.scale(10)).max(self.scale(40)),
                bottom: (rc.bottom - self.scale(6)).max(self.scale(20)),
            };
            SendMessageW(
                self.editor,
                EM_SETRECT_MSG,
                0,
                &pad as *const RECT as LPARAM,
            );
        }
    }

    fn apply_word_wrap(&self) {
        unsafe {
            SendMessageW(
                self.editor,
                EM_SETTARGETDEVICE,
                0,
                if self.settings.word_wrap { 0 } else { 1 },
            );
        }
    }

    fn apply_theme(&mut self) {
        self.dark_mode = match self.settings.theme {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::System => is_system_dark_mode(),
        };
        self.palette = Palette::for_mode(self.dark_mode);
        set_titlebar_dark_mode(self.hwnd, self.dark_mode);
        set_window_backdrop(self.hwnd, self.settings.backdrop);
        apply_menu_theme(self.dark_mode);
        apply_scrollbar_theme(self.editor, self.dark_mode);

        unsafe {
            if !self.card_edit_brush.is_null() {
                DeleteObject(self.card_edit_brush);
            }
            self.card_edit_brush = CreateSolidBrush(self.palette.editor_bg);
        }

        self.apply_editor_format();
        self.repaint_chrome();
        unsafe {
            InvalidateRect(self.gutter, null(), 1);
            InvalidateRect(self.find_edit, null(), 1);
            InvalidateRect(self.rep_edit, null(), 1);
        }
    }

    fn apply_opacity(&self) {
        set_window_opacity(
            self.hwnd,
            self.settings.opacity,
            self.settings.backdrop == BackdropMode::Solid,
        );
        self.repaint_chrome();
    }

    fn apply_pin(&self) {
        set_window_always_on_top(self.hwnd, self.settings.always_on_top);
        self.repaint_chrome();
    }

    fn repaint_chrome(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn update_window_title(&self) {
        if let Some(tab) = self.tabs.get(self.active_tab) {
            let prefix = if tab.is_dirty { "• " } else { "" };
            let title = to_wide(&format!("{prefix}{} — Rust Notepad", tab.title()));
            unsafe {
                SetWindowTextW(self.hwnd, title.as_ptr());
            }
        }
    }

    fn stash_active_tab(&mut self) {
        if self.active_tab >= self.tabs.len() {
            return;
        }
        let text = self.get_editor_text();
        let (sel_start_u16, _) = self.get_editor_selection_utf16();
        let cursor_char = utf16_to_char_index(&text, sel_start_u16);
        let tab = &mut self.tabs[self.active_tab];
        tab.update_dirty_from_text(&text);
        tab.cursor_char = cursor_char;
        tab.inactive_text = text;
    }

    fn load_active_tab_into_editor(&mut self) {
        if self.active_tab >= self.tabs.len() {
            return;
        }
        let text = std::mem::take(&mut self.tabs[self.active_tab].inactive_text);
        let cursor_char = self.tabs[self.active_tab].cursor_char.min(text.chars().count());
        let cursor_u16 = char_to_utf16_index(&text, cursor_char);
        self.set_editor_text(&text);
        self.set_editor_selection_utf16(cursor_u16, cursor_u16);
        unsafe {
            SetFocus(self.editor);
            InvalidateRect(self.gutter, null(), 1);
        }
        self.update_window_title();
        self.repaint_chrome();
    }

    fn switch_to_tab(&mut self, new_idx: usize) {
        if new_idx >= self.tabs.len() || new_idx == self.active_tab {
            return;
        }
        self.stash_active_tab();
        self.active_tab = new_idx;
        self.load_active_tab_into_editor();
        self.schedule_session_save();
    }

    fn new_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.stash_active_tab();
        }
        let num = self.next_untitled_num;
        self.next_untitled_num += 1;
        self.tabs.push(DocumentTab::new_untitled(num));
        self.active_tab = self.tabs.len() - 1;
        self.load_active_tab_into_editor();
        self.schedule_session_save();
    }

    fn open_path(&mut self, path: PathBuf) {
        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            t.path
                .as_ref()
                .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == canonical)
                .unwrap_or(false)
        }) {
            self.switch_to_tab(existing_idx);
            return;
        }

        let bytes = match std::fs::read(&canonical) {
            Ok(b) => b,
            Err(err) => {
                self.set_toast(format!("Open failed: {err}"));
                return;
            }
        };
        let (content, encoding, line_ending) = decode_bytes(&bytes);
        let new_tab = DocumentTab::from_file(canonical.clone(), content, encoding, line_ending);

        let replace_first = self.tabs.len() == 1
            && self.tabs[0].path.is_none()
            && !self.tabs[0].is_dirty
            && self.get_editor_text().is_empty();

        if replace_first {
            self.tabs[0] = new_tab;
            self.active_tab = 0;
        } else {
            self.stash_active_tab();
            self.tabs.push(new_tab);
            self.active_tab = self.tabs.len() - 1;
        }
        self.load_active_tab_into_editor();
        self.settings.push_recent(canonical);
        self.schedule_session_save();
    }

    fn save_tab(&mut self, idx: usize, force_save_as: bool) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        let text = if idx == self.active_tab {
            self.get_editor_text()
        } else {
            self.tabs[idx].inactive_text.clone()
        };

        let target_path = if !force_save_as {
            self.tabs[idx].path.clone()
        } else {
            None
        };

        let path = match target_path {
            Some(p) => p,
            None => {
                let title = self.tabs[idx].title();
                let init_dir = self.tabs[idx].path.as_deref().and_then(|p| p.parent());
                let Some(chosen) = show_save_file_dialog(self.hwnd, &title, init_dir) else {
                    return false;
                };
                chosen
            }
        };

        let encoding = self.tabs[idx].encoding;
        let line_ending = self.tabs[idx].line_ending;
        let bytes = encode_text(&text, encoding, line_ending);
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "file".to_owned());
                if force_save_as || self.tabs[idx].path.as_ref() != Some(&path) {
                    self.tabs[idx].mark_saved(path.clone(), &text);
                } else {
                    self.tabs[idx].mark_saved_in_place(&text);
                }
                self.settings.push_recent(path);
                self.update_window_title();
                self.set_toast(format!("Saved {name}"));
                self.schedule_session_save();
                true
            }
            Err(err) => {
                self.set_toast(format!("Save failed: {err}"));
                false
            }
        }
    }

    fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if idx == self.active_tab {
            let text = self.get_editor_text();
            self.tabs[idx].update_dirty_from_text(&text);
        }
        if self.tabs[idx].is_dirty {
            let title = self.tabs[idx].title();
            match prompt_save_changes(self.hwnd, &title) {
                SavePromptResult::Save => {
                    if !self.save_tab(idx, false) {
                        return;
                    }
                }
                SavePromptResult::DontSave => {}
                SavePromptResult::Cancel => return,
            }
        }

        let closing_active = idx == self.active_tab;
        self.tabs.remove(idx);

        if self.tabs.is_empty() {
            let num = self.next_untitled_num;
            self.next_untitled_num += 1;
            self.tabs.push(DocumentTab::new_untitled(num));
            self.active_tab = 0;
            self.load_active_tab_into_editor();
        } else if closing_active {
            self.active_tab = idx.min(self.tabs.len() - 1);
            self.load_active_tab_into_editor();
        } else if idx < self.active_tab {
            self.active_tab -= 1;
            self.repaint_chrome();
        } else {
            self.repaint_chrome();
        }
        self.schedule_session_save();
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = Some(msg.into());
        self.repaint_chrome();
        unsafe {
            SetTimer(self.hwnd, TIMER_CLEAR_TOAST, 3000, None);
        }
    }

    fn schedule_session_save(&self) {
        unsafe {
            SetTimer(self.hwnd, TIMER_SAVE_SESSION, 1500, None);
        }
    }

    fn persist_session_now(&self) {
        let active_text = self.get_editor_text();
        let (sel_start_u16, _) = self.get_editor_selection_utf16();
        let active_cursor_char = utf16_to_char_index(&active_text, sel_start_u16);

        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (text_ref, cursor_char, dirty) = if i == self.active_tab {
                    let mut tmp = t.clone();
                    tmp.update_dirty_from_text(&active_text);
                    (active_text.as_str(), active_cursor_char, tmp.is_dirty)
                } else {
                    (t.inactive_text.as_str(), t.cursor_char, t.is_dirty)
                };
                let unsaved_content = if t.path.is_none() || dirty {
                    Some(text_ref.to_owned())
                } else {
                    None
                };
                SavedTab {
                    path: t.path.clone(),
                    untitled_number: t.untitled_number,
                    unsaved_content,
                    encoding: t.encoding,
                    line_ending: t.line_ending,
                    cursor_char,
                }
            })
            .collect();

        let data = SessionData {
            settings: self.settings.clone(),
            tabs,
            active_tab: self.active_tab.min(self.tabs.len().saturating_sub(1)),
        };
        save_session(&data);
    }

    fn show_find_bar(&mut self, open: bool, with_replace: bool) {
        self.find_open = open;
        self.replace_open = open && with_replace;
        if open {
            let (s_u16, e_u16) = self.get_editor_selection_utf16();
            if e_u16 > s_u16 {
                let text = self.get_editor_text();
                let sc = utf16_to_char_index(&text, s_u16);
                let ec = utf16_to_char_index(&text, e_u16);
                let sb = char_to_byte_index(&text, sc);
                let eb = char_to_byte_index(&text, ec);
                let sel = &text[sb..eb];
                if !sel.contains('\n') {
                    let w = to_wide(sel);
                    unsafe {
                        SetWindowTextW(self.find_edit, w.as_ptr());
                    }
                }
            }
        }
        self.layout_children();
        if open {
            self.update_find_count();
            unsafe {
                SetFocus(self.find_edit);
                SendMessageW(
                    self.find_edit,
                    windows_sys::Win32::UI::Controls::EM_SETSEL,
                    0,
                    -1,
                );
            }
        } else {
            unsafe {
                SetFocus(self.editor);
            }
        }
        self.repaint_chrome();
    }

    fn compute_find_matches(&self, text: &str, query: &str) -> Result<Vec<(usize, usize)>, String> {
        if self.use_regex {
            find_all_matches_regex(text, query, self.match_case, self.whole_word)
        } else {
            Ok(find_all_matches(text, query, self.match_case, self.whole_word))
        }
    }

    fn check_active_file_external_change(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let was = tab.external_change_pending;
            if tab.check_external_change() && !was {
                self.layout_children();
                self.repaint_chrome();
            }
        }
    }

    fn reload_active_tab_from_disk(&mut self) {
        let Some(path) = self.tabs.get(self.active_tab).and_then(|t| t.path.clone()) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let (content, encoding, line_ending) = decode_bytes(&bytes);
                let prev_cursor = {
                    let text = self.get_editor_text();
                    let (s16, _) = self.get_editor_selection_utf16();
                    utf16_to_char_index(&text, s16)
                };
                let tab = &mut self.tabs[self.active_tab];
                tab.encoding = encoding;
                tab.line_ending = line_ending;
                tab.mark_saved_in_place(&content);
                tab.cursor_char = prev_cursor.min(content.chars().count());
                tab.inactive_text = content;
                self.load_active_tab_into_editor();
                self.layout_children();
                self.set_toast("Reloaded from disk");
                self.schedule_session_save();
            }
            Err(err) => self.set_toast(format!("Reload failed: {err}")),
        }
    }

    fn toggle_mini_mode(&mut self) {
        self.mini_mode = !self.mini_mode;
        if self.mini_mode {
            self.pre_mini_pin = self.settings.always_on_top;
            self.settings.always_on_top = true;
            if self.find_open {
                self.find_open = false;
                self.replace_open = false;
            }
            self.apply_pin();
        } else {
            self.settings.always_on_top = self.pre_mini_pin;
            self.apply_pin();
        }
        self.layout_children();
        self.repaint_chrome();
        unsafe { SetFocus(self.editor); }
    }

    fn duplicate_lines(&mut self) {
        let text = self.get_editor_text();
        let (s16, e16) = self.get_editor_selection_utf16();
        let sc = utf16_to_char_index(&text, s16.min(e16));
        let ec = utf16_to_char_index(&text, s16.max(e16));
        let (rs, re, rep, ns, ne) = plan_duplicate_lines(&text, sc, ec);
        let rs16 = char_to_utf16_index(&text, rs);
        let re16 = char_to_utf16_index(&text, re);
        let win_rep = rep.replace('\n', "\r\n");
        let w = to_wide(&win_rep);
        unsafe {
            SendMessageW(
                self.editor,
                EM_EXSETSEL,
                0,
                &CHARRANGE { cpMin: rs16 as i32, cpMax: re16 as i32 } as *const _ as LPARAM,
            );
            SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, w.as_ptr() as LPARAM);
        }
        let updated = self.get_editor_text();
        self.set_editor_selection_utf16(
            char_to_utf16_index(&updated, ns),
            char_to_utf16_index(&updated, ne),
        );
        self.on_editor_changed();
    }

    fn move_lines(&mut self, up: bool) {
        let text = self.get_editor_text();
        let (s16, e16) = self.get_editor_selection_utf16();
        let sc = utf16_to_char_index(&text, s16.min(e16));
        let ec = utf16_to_char_index(&text, s16.max(e16));
        let plan = if up {
            plan_move_lines_up(&text, sc, ec)
        } else {
            plan_move_lines_down(&text, sc, ec)
        };
        let Some((rs, re, rep, ns, ne)) = plan else {
            return;
        };
        let rs16 = char_to_utf16_index(&text, rs);
        let re16 = char_to_utf16_index(&text, re);
        let win_rep = rep.replace('\n', "\r\n");
        let w = to_wide(&win_rep);
        unsafe {
            SendMessageW(
                self.editor,
                EM_EXSETSEL,
                0,
                &CHARRANGE { cpMin: rs16 as i32, cpMax: re16 as i32 } as *const _ as LPARAM,
            );
            SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, w.as_ptr() as LPARAM);
        }
        let updated = self.get_editor_text();
        self.set_editor_selection_utf16(
            char_to_utf16_index(&updated, ns),
            char_to_utf16_index(&updated, ne),
        );
        self.on_editor_changed();
    }

    fn handle_auto_indent_enter(&mut self) {
        let text = self.get_editor_text();
        let (s16, _) = self.get_editor_selection_utf16();
        let sc = utf16_to_char_index(&text, s16);
        let indent = line_leading_indent(&text, sc);
        let insert = format!("\r\n{indent}");
        let w = to_wide(&insert);
        unsafe {
            SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, w.as_ptr() as LPARAM);
        }
        self.on_editor_changed();
    }

    fn update_find_count(&mut self) {
        if !self.find_open {
            return;
        }
        let query = Self::get_edit_text(self.find_edit);
        if query.is_empty() {
            self.find_count_text.clear();
            self.find_no_results = false;
        } else {
            let text = self.get_editor_text();
            match self.compute_find_matches(&text, &query) {
                Ok(matches) => {
                    if matches.is_empty() {
                        self.find_count_text = "No results".to_owned();
                        self.find_no_results = true;
                    } else {
                        self.find_count_text = format!("{} found", matches.len());
                        self.find_no_results = false;
                    }
                }
                Err(_) => {
                    self.find_count_text = "Bad regex".to_owned();
                    self.find_no_results = true;
                }
            }
        }
        self.repaint_chrome();
    }

    fn find_step(&mut self, forward: bool) {
        let query = Self::get_edit_text(self.find_edit);
        if query.is_empty() {
            self.set_toast("Enter text to search");
            return;
        }
        let text = self.get_editor_text();
        let matches = match self.compute_find_matches(&text, &query) {
            Ok(m) => m,
            Err(_) => {
                self.find_count_text = "Bad regex".to_owned();
                self.find_no_results = true;
                self.set_toast("Invalid regular expression");
                return;
            }
        };
        if matches.is_empty() {
            self.find_count_text = "No results".to_owned();
            self.find_no_results = true;
            self.set_toast(format!("Cannot find \"{query}\""));
            return;
        }
        let (sel_s_u16, _) = self.get_editor_selection_utf16();
        let cur_c = utf16_to_char_index(&text, sel_s_u16);
        let idx = if forward {
            matches.iter().position(|&(s, _)| s > cur_c).unwrap_or(0)
        } else {
            matches
                .iter()
                .rposition(|&(s, _)| s < cur_c)
                .unwrap_or(matches.len() - 1)
        };
        let (ms, me) = matches[idx];
        self.set_editor_selection_utf16(
            char_to_utf16_index(&text, ms),
            char_to_utf16_index(&text, me),
        );
        self.find_count_text = format!("{} of {}", idx + 1, matches.len());
        self.find_no_results = false;
        self.repaint_chrome();
    }

    fn replace_one(&mut self) {
        let query = Self::get_edit_text(self.find_edit);
        if query.is_empty() {
            return;
        }
        let replacement = Self::get_edit_text(self.rep_edit);
        let text = self.get_editor_text();
        let matches = match self.compute_find_matches(&text, &query) {
            Ok(m) => m,
            Err(_) => {
                self.set_toast("Invalid regular expression");
                return;
            }
        };
        if matches.is_empty() {
            self.set_toast(format!("Cannot find \"{query}\""));
            return;
        }
        let (s_u16, e_u16) = self.get_editor_selection_utf16();
        let sc = utf16_to_char_index(&text, s_u16);
        let ec = utf16_to_char_index(&text, e_u16);
        if matches.iter().any(|&(ms, me)| ms == sc && me == ec) {
            let final_rep = if self.use_regex {
                let sb = char_to_byte_index(&text, sc);
                let eb = char_to_byte_index(&text, ec);
                replace_all_matches_regex(
                    &text[sb..eb],
                    &query,
                    &replacement,
                    self.match_case,
                    self.whole_word,
                )
                .map(|(s, _)| s)
                .unwrap_or_else(|_| replacement.clone())
            } else {
                replacement.clone()
            };
            let rep_w = to_wide(&final_rep);
            unsafe {
                SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, rep_w.as_ptr() as LPARAM);
            }
            self.on_editor_changed();
            self.find_step(true);
            self.set_toast("Replaced 1 occurrence");
        } else {
            self.find_step(true);
        }
    }

    fn replace_all(&mut self) {
        let query = Self::get_edit_text(self.find_edit);
        if query.is_empty() {
            return;
        }
        let replacement = Self::get_edit_text(self.rep_edit);
        let text = self.get_editor_text();
        let result = if self.use_regex {
            replace_all_matches_regex(&text, &query, &replacement, self.match_case, self.whole_word)
        } else {
            Ok(replace_all_matches(&text, &query, &replacement, self.match_case, self.whole_word))
        };
        let (new_text, count) = match result {
            Ok(pair) => pair,
            Err(_) => {
                self.set_toast("Invalid regular expression");
                return;
            }
        };
        if count == 0 {
            self.set_toast(format!("Cannot find \"{query}\""));
            return;
        }
        let win_text = new_text.replace('\n', "\r\n");
        let w = to_wide(&win_text);
        unsafe {
            SendMessageW(
                self.editor,
                EM_EXSETSEL,
                0,
                &CHARRANGE { cpMin: 0, cpMax: -1 } as *const _ as LPARAM,
            );
            SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, w.as_ptr() as LPARAM);
        }
        self.on_editor_changed();
        self.update_find_count();
        self.set_toast(if count == 1 {
            "Replaced 1 occurrence".to_owned()
        } else {
            format!("Replaced {count} occurrences")
        });
    }

    fn insert_time_date(&mut self) {
        let stamp = Local::now().format("%H:%M %Y-%m-%d").to_string();
        let w = to_wide(&stamp);
        unsafe {
            SendMessageW(self.editor, EM_REPLACESEL_MSG, 1, w.as_ptr() as LPARAM);
        }
        self.on_editor_changed();
    }

    fn goto_line_dialog(&mut self) {
        let text = self.get_editor_text();
        let (sel_s_u16, _) = self.get_editor_selection_utf16();
        let cur_c = utf16_to_char_index(&text, sel_s_u16);
        let (cur_line, _) = line_col_at_char(&text, cur_c);
        let max_lines = line_count(&text);
        if let Some(target) = show_goto_line_dialog(
            self.hwnd,
            cur_line,
            max_lines,
            self.ui_font,
            self.dpi,
            self.dark_mode,
        ) {
            let line = target.clamp(1, max_lines);
            let ch = char_index_of_line(&text, line);
            let u16_pos = char_to_utf16_index(&text, ch);
            self.set_editor_selection_utf16(u16_pos, u16_pos);
            unsafe {
                SetFocus(self.editor);
                InvalidateRect(self.gutter, null(), 1);
            }
            self.repaint_chrome();
        }
    }

    fn on_editor_changed(&mut self) {
        if self.suppress_change || self.tabs.is_empty() {
            return;
        }
        let text = self.get_editor_text();
        let was_dirty = self.tabs[self.active_tab].is_dirty;
        self.tabs[self.active_tab].update_dirty_from_text(&text);
        if self.tabs[self.active_tab].is_dirty != was_dirty {
            self.update_window_title();
        }
        if self.find_open {
            self.update_find_count();
        }
        self.repaint_chrome();
        unsafe {
            InvalidateRect(self.gutter, null(), 1);
        }
        self.schedule_session_save();
    }

    fn has_external_banner(&self) -> bool {
        !self.mini_mode
            && self
                .tabs
                .get(self.active_tab)
                .map(|t| t.external_change_pending)
                .unwrap_or(false)
    }

    fn top_chrome_height(&self) -> i32 {
        if self.mini_mode {
            return self.scale(30);
        }
        let menu_h = self.scale(32);
        let tab_h = self.scale(34);
        let banner_h = if self.has_external_banner() {
            self.scale(34)
        } else {
            0
        };
        let find_h = if self.find_open {
            if self.replace_open {
                self.scale(78)
            } else {
                self.scale(44)
            }
        } else {
            0
        };
        menu_h + tab_h + banner_h + find_h
    }

    fn status_bar_height(&self) -> i32 {
        if self.settings.show_status_bar && !self.mini_mode {
            self.scale(26)
        } else {
            0
        }
    }

    fn layout_children(&self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(120);
        let h = (rc.bottom - rc.top).max(120);

        let top_y = self.top_chrome_height();
        let bot_h = self.status_bar_height();
        let editor_h = (h - top_y - bot_h).max(40);
        let gutter_w = if self.settings.show_line_numbers {
            self.scale(48)
        } else {
            0
        };

        unsafe {
            if self.find_open && !self.mini_mode {
                let banner_off = if self.has_external_banner() {
                    self.scale(34)
                } else {
                    0
                };
                let card_top = self.scale(66) + banner_off + self.scale(5);
                ShowWindow(self.find_edit, SW_SHOW);
                MoveWindow(
                    self.find_edit,
                    self.scale(42),
                    card_top + self.scale(8),
                    self.scale(216),
                    self.scale(20),
                    1,
                );
                if self.replace_open {
                    ShowWindow(self.rep_edit, SW_SHOW);
                    MoveWindow(
                        self.rep_edit,
                        self.scale(42),
                        card_top + self.scale(40),
                        self.scale(216),
                        self.scale(20),
                        1,
                    );
                } else {
                    ShowWindow(self.rep_edit, SW_HIDE);
                }
            } else {
                ShowWindow(self.find_edit, SW_HIDE);
                ShowWindow(self.rep_edit, SW_HIDE);
            }

            if self.settings.show_line_numbers && !self.mini_mode {
                ShowWindow(self.gutter, SW_SHOW);
                MoveWindow(self.gutter, 0, top_y, gutter_w, editor_h, 1);
            } else {
                ShowWindow(self.gutter, SW_HIDE);
            }

            MoveWindow(
                self.editor,
                gutter_w,
                top_y,
                (w - gutter_w).max(60),
                editor_h,
                1,
            );
        }
        self.apply_editor_padding();
    }

    fn paint_chrome(&mut self, hdc_out: HDC) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let top_h = self.top_chrome_height();
        let bot_h = self.status_bar_height();
        let p = self.palette;

        let mut hit_rects = std::mem::take(&mut self.hit_rects);
        hit_rects.clear();

        unsafe {
            let mem_dc = CreateCompatibleDC(hdc_out);
            let bmp = CreateCompatibleBitmap(hdc_out, w, h);
            let old_bmp = SelectObject(mem_dc, bmp);

            // Base chrome fill (top area + status bar + editor fallback)
            let bg_brush = CreateSolidBrush(p.chrome_bg);
            FillRect(mem_dc, &rc, bg_brush);
            DeleteObject(bg_brush);

            // Paint subtle editor backdrop behind Find card margin
            let ed_top_bg = if self.mini_mode { self.scale(30) } else { self.scale(66) };
            let ed_rect = RECT {
                left: 0,
                top: ed_top_bg,
                right: w,
                bottom: h - bot_h,
            };
            let ed_brush = CreateSolidBrush(p.editor_bg);
            FillRect(mem_dc, &ed_rect, ed_brush);
            DeleteObject(ed_brush);

            // ---------- MINI SCRATCHPAD MODE ----------
            if self.mini_mode {
                let bar_h = self.scale(30);
                let title_r = RECT {
                    left: self.scale(10),
                    top: 0,
                    right: w - self.scale(150),
                    bottom: bar_h,
                };
                let tname = self
                    .tabs
                    .get(self.active_tab)
                    .map(|t| {
                        if t.is_dirty {
                            format!("• {}", t.title())
                        } else {
                            t.title()
                        }
                    })
                    .unwrap_or_else(|| "Scratchpad".to_owned());
                draw_text_rect(
                    mem_dc,
                    &tname,
                    title_r,
                    p.muted,
                    self.ui_font_small,
                    DT_LEFT | DT_VCENTER,
                );

                let exp_r = RECT {
                    left: w - self.scale(74),
                    top: self.scale(5),
                    right: w - self.scale(8),
                    bottom: bar_h - self.scale(5),
                };
                fill_round_rect(
                    mem_dc,
                    exp_r,
                    self.scale(5),
                    if self.hover_zone == Some(HitZone::MiniExit) {
                        p.hover_bg
                    } else {
                        p.card_bg
                    },
                    Some(p.card_border),
                );
                draw_text_rect(
                    mem_dc,
                    "Expand",
                    exp_r,
                    p.text,
                    self.ui_font_small,
                    DT_CENTER | DT_VCENTER,
                );
                hit_rects.push(HitRect {
                    zone: HitZone::MiniExit,
                    rect: exp_r,
                });

                let pin_r = RECT {
                    left: exp_r.left - self.scale(66),
                    top: self.scale(5),
                    right: exp_r.left - self.scale(6),
                    bottom: bar_h - self.scale(5),
                };
                let pinned = self.settings.always_on_top;
                fill_round_rect(
                    mem_dc,
                    pin_r,
                    self.scale(5),
                    if pinned { p.accent_soft } else { p.card_bg },
                    Some(if pinned { p.accent } else { p.card_border }),
                );
                draw_text_rect(
                    mem_dc,
                    if pinned { "Pinned" } else { "Pin" },
                    pin_r,
                    if pinned { p.accent } else { p.muted },
                    if pinned { self.ui_font_bold } else { self.ui_font_small },
                    DT_CENTER | DT_VCENTER,
                );
                hit_rects.push(HitRect {
                    zone: HitZone::PinBtn,
                    rect: pin_r,
                });

                let div_pen = CreatePen(PS_SOLID as i32, 1, p.divider);
                let old_p = SelectObject(mem_dc, div_pen);
                MoveToEx(mem_dc, 0, bar_h - 1, null_mut());
                LineTo(mem_dc, w, bar_h - 1);
                SelectObject(mem_dc, old_p);
                DeleteObject(div_pen);

                self.hit_rects = hit_rects;
                BitBlt(hdc_out, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                SelectObject(mem_dc, old_bmp);
                DeleteObject(bmp);
                DeleteDC(mem_dc);
                return;
            }

            // ---------- ROW 1: Menu & Quick Controls Bar ----------
            let menu_h = self.scale(32);
            let mut mx = self.scale(10);
            for (label, zone, bw) in [
                ("File", HitZone::MenuFile, 44),
                ("Edit", HitZone::MenuEdit, 44),
                ("View", HitZone::MenuView, 48),
            ] {
                let r = RECT {
                    left: mx,
                    top: self.scale(4),
                    right: mx + self.scale(bw),
                    bottom: menu_h - self.scale(4),
                };
                if self.hover_zone == Some(zone) {
                    fill_round_rect(mem_dc, r, self.scale(5), p.hover_bg, None);
                }
                draw_text_rect(
                    mem_dc,
                    label,
                    r,
                    p.text,
                    self.ui_font,
                    DT_CENTER | DT_VCENTER,
                );
                self.hit_rects.push(HitRect { zone, rect: r });
                mx += self.scale(bw + 2);
            }

            // Right-side controls: [Backdrop ▾]  [===o---] 88%  [Pin / Pinned]
            let pin_w = self.scale(if self.settings.always_on_top { 66 } else { 52 });
            let pin_r = RECT {
                left: w - self.scale(10) - pin_w,
                top: self.scale(5),
                right: w - self.scale(10),
                bottom: menu_h - self.scale(5),
            };
            let pinned = self.settings.always_on_top;
            let pin_fill = if pinned {
                p.accent_soft
            } else if self.hover_zone == Some(HitZone::PinBtn) {
                p.hover_bg
            } else {
                p.card_bg
            };
            let pin_border = if pinned { p.accent } else { p.card_border };
            fill_round_rect(mem_dc, pin_r, self.scale(6), pin_fill, Some(pin_border));
            draw_text_rect(
                mem_dc,
                if pinned { "Pinned" } else { "Pin" },
                pin_r,
                if pinned { p.accent } else { p.muted },
                if pinned {
                    self.ui_font_bold
                } else {
                    self.ui_font_small
                },
                DT_CENTER | DT_VCENTER,
            );
            self.hit_rects.push(HitRect {
                zone: HitZone::PinBtn,
                rect: pin_r,
            });

            // Opacity % readout
            let pct_r = RECT {
                left: pin_r.left - self.scale(42),
                top: self.scale(4),
                right: pin_r.left - self.scale(8),
                bottom: menu_h - self.scale(4),
            };
            draw_text_rect(
                mem_dc,
                &format!("{:.0}%", self.settings.opacity * 100.0),
                pct_r,
                p.muted,
                self.ui_font_small,
                DT_RIGHT | DT_VCENTER,
            );

            // Custom slim Opacity slider
            let sl_w = self.scale(88);
            let sl_hit = RECT {
                left: pct_r.left - self.scale(6) - sl_w,
                top: self.scale(5),
                right: pct_r.left - self.scale(6),
                bottom: menu_h - self.scale(5),
            };
            self.slider_rect = sl_hit;
            let track_cy = (sl_hit.top + sl_hit.bottom) / 2;
            let track_r = RECT {
                left: sl_hit.left + self.scale(5),
                top: track_cy - self.scale(2),
                right: sl_hit.right - self.scale(5),
                bottom: track_cy + self.scale(2),
            };
            fill_round_rect(mem_dc, track_r, self.scale(2), p.slider_track, None);
            let norm = ((self.settings.opacity - MIN_OPACITY) / (MAX_OPACITY - MIN_OPACITY))
                .clamp(0.0, 1.0);
            let thumb_x = track_r.left + ((track_r.right - track_r.left) as f32 * norm).round() as i32;
            let fill_r = RECT {
                left: track_r.left,
                top: track_r.top,
                right: thumb_x.max(track_r.left + self.scale(3)),
                bottom: track_r.bottom,
            };
            fill_round_rect(mem_dc, fill_r, self.scale(2), p.accent, None);
            let tr = self.scale(6);
            let knob_brush = CreateSolidBrush(p.accent);
            let knob_pen = CreatePen(PS_SOLID as i32, 1, p.card_bg);
            let ob = SelectObject(mem_dc, knob_brush);
            let op = SelectObject(mem_dc, knob_pen);
            Ellipse(mem_dc, thumb_x - tr, track_cy - tr, thumb_x + tr, track_cy + tr);
            SelectObject(mem_dc, op);
            SelectObject(mem_dc, ob);
            DeleteObject(knob_pen);
            DeleteObject(knob_brush);
            self.hit_rects.push(HitRect {
                zone: HitZone::OpacitySlider,
                rect: sl_hit,
            });

            // Backdrop selector pill
            let bd_w = self.scale(78);
            let bd_r = RECT {
                left: sl_hit.left - self.scale(10) - bd_w,
                top: self.scale(5),
                right: sl_hit.left - self.scale(10),
                bottom: menu_h - self.scale(5),
            };
            fill_round_rect(
                mem_dc,
                bd_r,
                self.scale(6),
                if self.hover_zone == Some(HitZone::BackdropBtn) {
                    p.hover_bg
                } else {
                    p.card_bg
                },
                Some(p.card_border),
            );
            draw_text_rect(
                mem_dc,
                &format!("{} ▾", self.settings.backdrop.short_label()),
                bd_r,
                p.text,
                self.ui_font_small,
                DT_CENTER | DT_VCENTER,
            );
            self.hit_rects.push(HitRect {
                zone: HitZone::BackdropBtn,
                rect: bd_r,
            });

            // ---------- ROW 2: Rounded Windows 11 Tab Strip ----------
            let tab_top = menu_h + self.scale(2);
            let tab_bottom = menu_h + self.scale(34);
            let mut tx = self.scale(10);
            let max_tabs_right = w - self.scale(42);
            let tab_count = self.tabs.len().max(1);
            let avail = (max_tabs_right - tx).max(self.scale(80));
            let each_w = (avail / tab_count as i32 - self.scale(4))
                .clamp(self.scale(88), self.scale(200));

            for (idx, tab) in self.tabs.iter().enumerate() {
                if tx + self.scale(64) > max_tabs_right {
                    break;
                }
                let tw = each_w.min(max_tabs_right - tx);
                let is_active = idx == self.active_tab;
                let r = RECT {
                    left: tx,
                    top: tab_top,
                    right: tx + tw,
                    bottom: tab_bottom - self.scale(2),
                };
                let hovered = self.hover_zone == Some(HitZone::Tab(idx))
                    || self.hover_zone == Some(HitZone::TabClose(idx));
                let bg = if is_active {
                    p.card_bg
                } else if hovered {
                    p.hover_bg
                } else {
                    p.chrome_bg
                };
                let border = if is_active { Some(p.card_border) } else { None };
                fill_round_rect(mem_dc, r, self.scale(7), bg, border);

                // Sky-blue bottom accent bar on active tab
                if is_active {
                    let accent_bar = RECT {
                        left: r.left + self.scale(10),
                        top: r.bottom - self.scale(3),
                        right: r.right - self.scale(10),
                        bottom: r.bottom - self.scale(1),
                    };
                    fill_round_rect(mem_dc, accent_bar, 1, p.accent, None);
                }

                // Close × button
                let cr = RECT {
                    left: r.right - self.scale(24),
                    top: r.top + self.scale(5),
                    right: r.right - self.scale(6),
                    bottom: r.bottom - self.scale(6),
                };
                let close_hov = self.hover_zone == Some(HitZone::TabClose(idx));
                if close_hov {
                    fill_round_rect(mem_dc, cr, self.scale(4), p.close_hover_bg, None);
                }
                draw_text_rect(
                    mem_dc,
                    "×",
                    cr,
                    if close_hov { rgb(255, 255, 255) } else { p.muted },
                    self.ui_font,
                    DT_CENTER | DT_VCENTER,
                );

                // Tab title (+ blue dot when dirty)
                let mut label_left = r.left + self.scale(10);
                if tab.is_dirty {
                    let dot_r = self.scale(3);
                    let dot_cy = (r.top + r.bottom) / 2;
                    let db = CreateSolidBrush(p.accent);
                    let ob = SelectObject(mem_dc, db);
                    let op = SelectObject(
                        mem_dc,
                        windows_sys::Win32::Graphics::Gdi::GetStockObject(NULL_PEN as i32),
                    );
                    Ellipse(
                        mem_dc,
                        label_left,
                        dot_cy - dot_r,
                        label_left + dot_r * 2,
                        dot_cy + dot_r,
                    );
                    SelectObject(mem_dc, op);
                    SelectObject(mem_dc, ob);
                    DeleteObject(db);
                    label_left += self.scale(11);
                }
                let tr = RECT {
                    left: label_left,
                    top: r.top,
                    right: cr.left - self.scale(4),
                    bottom: r.bottom,
                };
                draw_text_rect(
                    mem_dc,
                    &tab.title(),
                    tr,
                    if is_active { p.text } else { p.muted },
                    if is_active {
                        self.ui_font_bold
                    } else {
                        self.ui_font
                    },
                    DT_LEFT | DT_VCENTER,
                );

                self.hit_rects.push(HitRect {
                    zone: HitZone::TabClose(idx),
                    rect: cr,
                });
                self.hit_rects.push(HitRect {
                    zone: HitZone::Tab(idx),
                    rect: r,
                });
                tx += tw + self.scale(4);
            }

            // "+" New Tab pill button
            let plus_r = RECT {
                left: tx + self.scale(2),
                top: tab_top + self.scale(2),
                right: tx + self.scale(28),
                bottom: tab_bottom - self.scale(4),
            };
            fill_round_rect(
                mem_dc,
                plus_r,
                self.scale(6),
                if self.hover_zone == Some(HitZone::NewTabBtn) {
                    p.hover_bg
                } else {
                    p.chrome_bg
                },
                if self.hover_zone == Some(HitZone::NewTabBtn) {
                    Some(p.card_border)
                } else {
                    None
                },
            );
            draw_text_rect(
                mem_dc,
                "+",
                plus_r,
                p.text,
                self.ui_font_bold,
                DT_CENTER | DT_VCENTER,
            );
            self.hit_rects.push(HitRect {
                zone: HitZone::NewTabBtn,
                rect: plus_r,
            });

            // Subtle divider line below tab strip
            let div_pen = CreatePen(PS_SOLID as i32, 1, p.divider);
            let old_p = SelectObject(mem_dc, div_pen);
            MoveToEx(mem_dc, 0, menu_h + self.scale(34) - 1, null_mut());
            LineTo(mem_dc, w, menu_h + self.scale(34) - 1);
            SelectObject(mem_dc, old_p);
            DeleteObject(div_pen);

            // ---------- OPTIONAL: External File-Change Banner ----------
            let mut next_card_top = self.scale(66);
            if self.has_external_banner() {
                let br = RECT {
                    left: self.scale(10),
                    top: next_card_top + self.scale(4),
                    right: (w - self.scale(10)).max(self.scale(420)),
                    bottom: next_card_top + self.scale(30),
                };
                fill_round_rect(mem_dc, br, self.scale(6), p.accent_soft, Some(p.accent));
                let msg_r = RECT {
                    left: br.left + self.scale(12),
                    top: br.top,
                    right: br.right - self.scale(148),
                    bottom: br.bottom,
                };
                draw_text_rect(
                    mem_dc,
                    "This file changed outside Rust Notepad.",
                    msg_r,
                    p.text,
                    self.ui_font_small,
                    DT_LEFT | DT_VCENTER,
                );
                let ig_r = RECT {
                    left: br.right - self.scale(66),
                    top: br.top + self.scale(3),
                    right: br.right - self.scale(6),
                    bottom: br.bottom - self.scale(3),
                };
                fill_round_rect(
                    mem_dc,
                    ig_r,
                    self.scale(4),
                    if self.hover_zone == Some(HitZone::BannerIgnore) { p.hover_bg } else { p.card_bg },
                    Some(p.card_border),
                );
                draw_text_rect(mem_dc, "Ignore", ig_r, p.muted, self.ui_font_small, DT_CENTER | DT_VCENTER);
                hit_rects.push(HitRect { zone: HitZone::BannerIgnore, rect: ig_r });

                let rl_r = RECT {
                    left: ig_r.left - self.scale(68),
                    top: br.top + self.scale(3),
                    right: ig_r.left - self.scale(6),
                    bottom: br.bottom - self.scale(3),
                };
                fill_round_rect(
                    mem_dc,
                    rl_r,
                    self.scale(4),
                    p.accent,
                    None,
                );
                draw_text_rect(mem_dc, "Reload", rl_r, rgb(255, 255, 255), self.ui_font_small, DT_CENTER | DT_VCENTER);
                hit_rects.push(HitRect { zone: HitZone::BannerReload, rect: rl_r });

                next_card_top += self.scale(34);
            }

            // ---------- OPTIONAL: Rounded Find & Replace Card ----------
            if self.find_open {
                let card_r = RECT {
                    left: self.scale(10),
                    top: next_card_top + self.scale(5),
                    right: (w - self.scale(10)).max(self.scale(540)),
                    bottom: top_h - self.scale(4),
                };
                fill_round_rect(mem_dc, card_r, self.scale(8), p.card_bg, Some(p.card_border));

                let draw_mini_btn =
                    |rects: &mut Vec<HitRect>, r: RECT, lbl: &str, zone: HitZone, active: bool| {
                        let hov = self.hover_zone == Some(zone);
                        let fbg = if active {
                            p.accent_soft
                        } else if hov {
                            p.hover_bg
                        } else {
                            p.card_bg
                        };
                        let fbd = if active { Some(p.accent) } else { None };
                        fill_round_rect(mem_dc, r, self.scale(5), fbg, fbd);
                        draw_text_rect(
                            mem_dc,
                            lbl,
                            r,
                            if active { p.accent } else { p.text },
                            self.ui_font_small,
                            DT_CENTER | DT_VCENTER,
                        );
                        rects.push(HitRect { zone, rect: r });
                    };

                // Chevron toggle replace
                let chev_r = RECT {
                    left: card_r.left + self.scale(6),
                    top: card_r.top + self.scale(6),
                    right: card_r.left + self.scale(26),
                    bottom: card_r.top + self.scale(30),
                };
                draw_mini_btn(
                    &mut hit_rects,
                    chev_r,
                    if self.replace_open { "v" } else { ">" },
                    HitZone::FindToggleReplace,
                    false,
                );

                // Rounded input border behind find_edit
                let find_box = RECT {
                    left: self.scale(38),
                    top: card_r.top + self.scale(5),
                    right: self.scale(262),
                    bottom: card_r.top + self.scale(31),
                };
                fill_round_rect(mem_dc, find_box, self.scale(5), p.editor_bg, Some(p.card_border));

                let mut bx = find_box.right + self.scale(8);
                let bt = card_r.top + self.scale(6);
                let bb = card_r.top + self.scale(30);

                let case_r = RECT { left: bx, top: bt, right: bx + self.scale(30), bottom: bb };
                draw_mini_btn(&mut hit_rects, case_r, "Aa", HitZone::FindCase, self.match_case);
                bx += self.scale(34);

                let word_r = RECT { left: bx, top: bt, right: bx + self.scale(36), bottom: bb };
                draw_mini_btn(&mut hit_rects, word_r, "[ab]", HitZone::FindWord, self.whole_word);
                bx += self.scale(40);

                let regex_r = RECT { left: bx, top: bt, right: bx + self.scale(28), bottom: bb };
                draw_mini_btn(&mut hit_rects, regex_r, ".*", HitZone::FindRegex, self.use_regex);
                bx += self.scale(34);

                let prev_r = RECT { left: bx, top: bt, right: bx + self.scale(28), bottom: bb };
                draw_mini_btn(&mut hit_rects, prev_r, "▲", HitZone::FindPrev, false);
                bx += self.scale(32);

                let next_r = RECT { left: bx, top: bt, right: bx + self.scale(28), bottom: bb };
                draw_mini_btn(&mut hit_rects, next_r, "▼", HitZone::FindNext, false);
                bx += self.scale(38);

                if !self.find_count_text.is_empty() {
                    let cr = RECT { left: bx, top: bt, right: bx + self.scale(100), bottom: bb };
                    draw_text_rect(
                        mem_dc,
                        &self.find_count_text,
                        cr,
                        if self.find_no_results { p.danger_text } else { p.muted },
                        self.ui_font_small,
                        DT_LEFT | DT_VCENTER,
                    );
                }

                let fclose_r = RECT {
                    left: card_r.right - self.scale(30),
                    top: bt,
                    right: card_r.right - self.scale(6),
                    bottom: bb,
                };
                draw_mini_btn(&mut hit_rects, fclose_r, "×", HitZone::FindClose, false);

                if self.replace_open {
                    let rep_box = RECT {
                        left: self.scale(38),
                        top: card_r.top + self.scale(37),
                        right: self.scale(262),
                        bottom: card_r.top + self.scale(63),
                    };
                    fill_round_rect(mem_dc, rep_box, self.scale(5), p.editor_bg, Some(p.card_border));

                    let rt = card_r.top + self.scale(38);
                    let rb = card_r.top + self.scale(62);
                    let r1 = RECT {
                        left: rep_box.right + self.scale(8),
                        top: rt,
                        right: rep_box.right + self.scale(74),
                        bottom: rb,
                    };
                    draw_mini_btn(&mut hit_rects, r1, "Replace", HitZone::RepOne, false);
                    let r2 = RECT {
                        left: r1.right + self.scale(6),
                        top: rt,
                        right: r1.right + self.scale(88),
                        bottom: rb,
                    };
                    draw_mini_btn(&mut hit_rects, r2, "Replace All", HitZone::RepAll, false);
                }
            }

            // ---------- BOTTOM: Sleek Interactive Status Bar ----------
            if bot_h > 0 {
                let sb_top = h - bot_h;
                let sb_rect = RECT {
                    left: 0,
                    top: sb_top,
                    right: w,
                    bottom: h,
                };
                let sb_brush = CreateSolidBrush(p.chrome_bg);
                FillRect(mem_dc, &sb_rect, sb_brush);
                DeleteObject(sb_brush);

                let sdiv = CreatePen(PS_SOLID as i32, 1, p.divider);
                let op = SelectObject(mem_dc, sdiv);
                MoveToEx(mem_dc, 0, sb_top, null_mut());
                LineTo(mem_dc, w, sb_top);
                SelectObject(mem_dc, op);
                DeleteObject(sdiv);

                let text = self.get_editor_text();
                let (s16, e16) = self.get_editor_selection_utf16();
                let sc = utf16_to_char_index(&text, s16.min(e16));
                let ec = utf16_to_char_index(&text, s16.max(e16));
                let (line, col) = line_col_at_char(&text, ec);
                let (chars, words) = word_and_char_counts(&text);

                let left_text = if let Some(ref msg) = self.toast_msg {
                    format!("Ln {line}, Col {col}   ·   {msg}")
                } else if ec > sc {
                    format!(
                        "Ln {line}, Col {col}   ·   {} selected   ·   {chars} chars, {words} words",
                        ec - sc
                    )
                } else {
                    format!("Ln {line}, Col {col}   ·   {chars} chars, {words} words")
                };
                let lr = RECT {
                    left: self.scale(14),
                    top: sb_top,
                    right: w - self.scale(310),
                    bottom: h,
                };
                draw_text_rect(
                    mem_dc,
                    &left_text,
                    lr,
                    if self.toast_msg.is_some() || ec > sc {
                        p.accent
                    } else {
                        p.muted
                    },
                    self.ui_font_small,
                    DT_LEFT | DT_VCENTER,
                );

                // Right interactive status chips
                let mut rx = w - self.scale(10);
                let draw_chip = |rects: &mut Vec<HitRect>, rx: &mut i32, lbl: &str, cw: i32, zone: HitZone, accent_txt: bool| {
                    let r = RECT {
                        left: *rx - cw,
                        top: sb_top + self.scale(3),
                        right: *rx,
                        bottom: h - self.scale(3),
                    };
                    if self.hover_zone == Some(zone) {
                        fill_round_rect(mem_dc, r, self.scale(4), p.hover_bg, None);
                    }
                    draw_text_rect(
                        mem_dc,
                        lbl,
                        r,
                        if accent_txt { p.accent } else { p.muted },
                        self.ui_font_small,
                        DT_CENTER | DT_VCENTER,
                    );
                    rects.push(HitRect { zone, rect: r });
                    *rx = r.left - self.scale(6);
                };

                let mode_chip = if self.settings.backdrop == BackdropMode::Solid {
                    format!(
                        "Solid{}",
                        if self.settings.always_on_top { " · Pin" } else { "" }
                    )
                } else {
                    format!(
                        "{} · {:.0}%{}",
                        self.settings.backdrop.short_label(),
                        self.settings.opacity * 100.0,
                        if self.settings.always_on_top { " · Pin" } else { "" }
                    )
                };
                draw_chip(
                    &mut hit_rects,
                    &mut rx,
                    &mode_chip,
                    self.scale(if self.settings.always_on_top { 120 } else { 88 }),
                    HitZone::StatusPin,
                    self.settings.always_on_top,
                );

                if let Some(tab) = self.tabs.get(self.active_tab) {
                    draw_chip(
                        &mut hit_rects,
                        &mut rx,
                        tab.encoding.short_label(),
                        self.scale(72),
                        HitZone::StatusEnc,
                        false,
                    );
                    draw_chip(
                        &mut hit_rects,
                        &mut rx,
                        tab.line_ending.short_label(),
                        self.scale(44),
                        HitZone::StatusEol,
                        false,
                    );
                }
                let zoom_pct = ((self.settings.font_size / DEFAULT_FONT_SIZE) * 100.0).round();
                draw_chip(
                    &mut hit_rects,
                    &mut rx,
                    &format!("{zoom_pct:.0}%"),
                    self.scale(44),
                    HitZone::StatusZoom,
                    false,
                );
            }

            // Merge any directly-pushed hit_rects from earlier sections
            hit_rects.extend(self.hit_rects.drain(..));
            self.hit_rects = hit_rects;

            BitBlt(hdc_out, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
        }
    }

    fn hit_test(&self, x: i32, y: i32) -> Option<HitZone> {
        for hr in &self.hit_rects {
            if pt_in_rect(&hr.rect, x, y) {
                return Some(hr.zone);
            }
        }
        None
    }

    fn set_opacity_from_x(&mut self, x: i32) {
        let left = self.slider_rect.left + self.scale(5);
        let right = self.slider_rect.right - self.scale(5);
        let span = (right - left).max(1) as f32;
        let norm = ((x - left) as f32 / span).clamp(0.0, 1.0);
        self.settings.opacity = MIN_OPACITY + norm * (MAX_OPACITY - MIN_OPACITY);
        if self.settings.backdrop == BackdropMode::Solid {
            self.settings.backdrop = BackdropMode::Acrylic;
            set_window_backdrop(self.hwnd, self.settings.backdrop);
        }
        self.apply_opacity();
        self.schedule_session_save();
    }

    fn anchor_popup_screen(&self, zone: HitZone) -> (i32, i32) {
        let mut pt = POINT { x: 0, y: 0 };
        if let Some(hr) = self.hit_rects.iter().find(|h| h.zone == zone) {
            pt.x = hr.rect.left;
            pt.y = hr.rect.bottom + 2;
        }
        unsafe {
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut pt);
        }
        (pt.x, pt.y)
    }

    fn show_file_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, IDM_FILE_NEW, to_wide("New Tab\tCtrl+T").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_FILE_OPEN, to_wide("Open...\tCtrl+O").as_ptr());
            let recent = CreatePopupMenu();
            if self.settings.recent_files.is_empty() {
                AppendMenuW(recent, MF_STRING | MF_GRAYED, 0, to_wide("(No recent files)").as_ptr());
            } else {
                for (i, path) in self.settings.recent_files.iter().enumerate() {
                    AppendMenuW(
                        recent,
                        MF_STRING,
                        IDM_FILE_RECENT_BASE + i,
                        to_wide(&path.to_string_lossy()).as_ptr(),
                    );
                }
                AppendMenuW(recent, MF_SEPARATOR, 0, null());
                AppendMenuW(recent, MF_STRING, IDM_FILE_RECENT_CLEAR, to_wide("Clear Recent").as_ptr());
            }
            AppendMenuW(menu, MF_POPUP, recent as usize, to_wide("Recent Files").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_FILE_SAVE, to_wide("Save\tCtrl+S").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_FILE_SAVE_AS, to_wide("Save As...\tCtrl+Shift+S").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_FILE_CLOSE_TAB, to_wide("Close Tab\tCtrl+W").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_FILE_EXIT, to_wide("Exit").as_ptr());

            let (sx, sy) = self.anchor_popup_screen(HitZone::MenuFile);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, sx, sy, 0, self.hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 {
                self.handle_menu_command(cmd as usize);
            }
        }
    }

    fn show_edit_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            let can_undo = SendMessageW(self.editor, EM_CANUNDO, 0, 0) != 0;
            let can_redo = SendMessageW(self.editor, EM_CANREDO, 0, 0) != 0;
            AppendMenuW(menu, MF_STRING | if can_undo { 0 } else { MF_GRAYED }, IDM_EDIT_UNDO, to_wide("Undo\tCtrl+Z").as_ptr());
            AppendMenuW(menu, MF_STRING | if can_redo { 0 } else { MF_GRAYED }, IDM_EDIT_REDO, to_wide("Redo\tCtrl+Y").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_CUT, to_wide("Cut\tCtrl+X").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_COPY, to_wide("Copy\tCtrl+C").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_PASTE, to_wide("Paste\tCtrl+V").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_DELETE, to_wide("Delete").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_FIND, to_wide("Find...\tCtrl+F").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_REPLACE, to_wide("Replace...\tCtrl+H").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_GOTO, to_wide("Go to Line...\tCtrl+G").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_DUP_LINE, to_wide("Duplicate Line\tCtrl+D").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_MOVE_UP, to_wide("Move Line Up\tAlt+Up").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_MOVE_DOWN, to_wide("Move Line Down\tAlt+Down").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_SELECT_ALL, to_wide("Select All\tCtrl+A").as_ptr());
            AppendMenuW(menu, MF_STRING, IDM_EDIT_TIMEDATE, to_wide("Time/Date\tF5").as_ptr());

            let (sx, sy) = self.anchor_popup_screen(HitZone::MenuEdit);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, sx, sy, 0, self.hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 {
                self.handle_menu_command(cmd as usize);
            }
        }
    }

    fn show_view_menu(&mut self) {
        let chk = |b: bool| if b { MF_CHECKED } else { MF_UNCHECKED };
        unsafe {
            let menu = CreatePopupMenu();
            let zoom = CreatePopupMenu();
            AppendMenuW(zoom, MF_STRING, IDM_VIEW_ZOOM_IN, to_wide("Zoom In\tCtrl++").as_ptr());
            AppendMenuW(zoom, MF_STRING, IDM_VIEW_ZOOM_OUT, to_wide("Zoom Out\tCtrl+-").as_ptr());
            AppendMenuW(zoom, MF_STRING, IDM_VIEW_ZOOM_RESET, to_wide("Restore Default\tCtrl+0").as_ptr());
            AppendMenuW(menu, MF_POPUP, zoom as usize, to_wide("Zoom").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.settings.word_wrap), IDM_VIEW_WRAP, to_wide("Word Wrap\tAlt+Z").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.settings.auto_indent), IDM_VIEW_AUTO_INDENT, to_wide("Auto-Indent on Enter").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.settings.show_line_numbers), IDM_VIEW_LINE_NUMS, to_wide("Line Numbers").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.settings.show_status_bar), IDM_VIEW_STATUS_BAR, to_wide("Status Bar").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.settings.always_on_top), IDM_VIEW_ALWAYS_ON_TOP, to_wide("Always on Top\tCtrl+Alt+T").as_ptr());
            AppendMenuW(menu, MF_STRING | chk(self.mini_mode), IDM_VIEW_MINI_MODE, to_wide("Mini Scratchpad Mode\tF11").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            let font = CreatePopupMenu();
            AppendMenuW(font, MF_STRING | chk(!self.settings.proportional_font), IDM_VIEW_FONT_MONO, to_wide("Monospace (Cascadia Mono)").as_ptr());
            AppendMenuW(font, MF_STRING | chk(self.settings.proportional_font), IDM_VIEW_FONT_SANS, to_wide("Sans-Serif (Segoe UI)").as_ptr());
            AppendMenuW(menu, MF_POPUP, font as usize, to_wide("Font").as_ptr());
            let theme = CreatePopupMenu();
            AppendMenuW(theme, MF_STRING | chk(self.settings.theme == ThemePreference::System), IDM_VIEW_THEME_SYS, to_wide("System").as_ptr());
            AppendMenuW(theme, MF_STRING | chk(self.settings.theme == ThemePreference::Dark), IDM_VIEW_THEME_DARK, to_wide("Dark").as_ptr());
            AppendMenuW(theme, MF_STRING | chk(self.settings.theme == ThemePreference::Light), IDM_VIEW_THEME_LIGHT, to_wide("Light").as_ptr());
            AppendMenuW(menu, MF_POPUP, theme as usize, to_wide("Theme").as_ptr());

            let (sx, sy) = self.anchor_popup_screen(HitZone::MenuView);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, sx, sy, 0, self.hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 {
                self.handle_menu_command(cmd as usize);
            }
        }
    }

    fn show_backdrop_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            for (i, mode) in BackdropMode::ALL.iter().enumerate() {
                let checked = self.settings.backdrop == *mode;
                AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                    i + 1,
                    to_wide(mode.label()).as_ptr(),
                );
            }
            let (sx, sy) = self.anchor_popup_screen(HitZone::BackdropBtn);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, sx, sy, 0, self.hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 && (cmd as usize) <= BackdropMode::ALL.len() {
                self.settings.backdrop = BackdropMode::ALL[cmd as usize - 1];
                set_window_backdrop(self.hwnd, self.settings.backdrop);
                self.apply_opacity();
                self.schedule_session_save();
            }
        }
    }

    fn show_encoding_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            for (i, enc) in TextEncoding::ALL.iter().enumerate() {
                let checked = self.tabs[self.active_tab].encoding == *enc;
                AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                    i + 1,
                    to_wide(enc.label()).as_ptr(),
                );
            }
            let mut pt = POINT { x: 0, y: 0 };
            if let Some(hr) = self.hit_rects.iter().find(|h| h.zone == HitZone::StatusEnc) {
                pt.x = hr.rect.left;
                pt.y = hr.rect.top;
            }
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut pt);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD, pt.x, pt.y, 0, self.hwnd, null());
            DestroyMenu(menu);
            if cmd > 0 && (cmd as usize) <= TextEncoding::ALL.len() {
                let chosen = TextEncoding::ALL[cmd as usize - 1];
                if self.tabs[self.active_tab].encoding != chosen {
                    self.tabs[self.active_tab].encoding = chosen;
                    let text = self.get_editor_text();
                    self.tabs[self.active_tab].update_dirty_from_text(&text);
                    self.update_window_title();
                    self.repaint_chrome();
                    self.schedule_session_save();
                }
            }
        }
    }

    fn handle_menu_command(&mut self, id: usize) {
        match id {
            IDM_FILE_NEW => self.new_tab(),
            IDM_FILE_OPEN => {
                for p in show_open_file_dialog(self.hwnd) {
                    self.open_path(p);
                }
            }
            IDM_FILE_SAVE => {
                self.save_tab(self.active_tab, false);
            }
            IDM_FILE_SAVE_AS => {
                self.save_tab(self.active_tab, true);
            }
            IDM_FILE_CLOSE_TAB => self.close_tab(self.active_tab),
            IDM_FILE_EXIT => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            IDM_FILE_RECENT_CLEAR => {
                self.settings.recent_files.clear();
                self.schedule_session_save();
            }
            id if (IDM_FILE_RECENT_BASE..IDM_FILE_RECENT_BASE + 32).contains(&id) => {
                let idx = id - IDM_FILE_RECENT_BASE;
                if let Some(path) = self.settings.recent_files.get(idx).cloned() {
                    self.open_path(path);
                }
            }
            IDM_EDIT_UNDO => unsafe {
                if SendMessageW(self.editor, EM_CANUNDO, 0, 0) != 0 {
                    SendMessageW(self.editor, EM_UNDO, 0, 0);
                }
            },
            IDM_EDIT_REDO => unsafe {
                if SendMessageW(self.editor, EM_CANREDO, 0, 0) != 0 {
                    SendMessageW(self.editor, EM_REDO, 0, 0);
                }
            },
            IDM_EDIT_CUT => unsafe { SendMessageW(self.editor, WM_CUT_MSG, 0, 0); },
            IDM_EDIT_COPY => unsafe { SendMessageW(self.editor, WM_COPY_MSG, 0, 0); },
            IDM_EDIT_PASTE => unsafe { SendMessageW(self.editor, WM_PASTE_MSG, 0, 0); },
            IDM_EDIT_DELETE => unsafe { SendMessageW(self.editor, WM_CLEAR_MSG, 0, 0); },
            IDM_EDIT_SELECT_ALL => unsafe {
                SendMessageW(
                    self.editor,
                    EM_EXSETSEL,
                    0,
                    &CHARRANGE { cpMin: 0, cpMax: -1 } as *const _ as LPARAM,
                );
            },
            IDM_EDIT_FIND => self.show_find_bar(true, false),
            IDM_EDIT_REPLACE => self.show_find_bar(true, true),
            IDM_EDIT_GOTO => self.goto_line_dialog(),
            IDM_EDIT_DUP_LINE => self.duplicate_lines(),
            IDM_EDIT_MOVE_UP => self.move_lines(true),
            IDM_EDIT_MOVE_DOWN => self.move_lines(false),
            IDM_EDIT_TIMEDATE => self.insert_time_date(),
            IDM_VIEW_AUTO_INDENT => {
                self.settings.auto_indent = !self.settings.auto_indent;
                self.set_toast(if self.settings.auto_indent { "Auto-Indent on" } else { "Auto-Indent off" });
                self.schedule_session_save();
            }
            IDM_VIEW_MINI_MODE => self.toggle_mini_mode(),
            IDM_VIEW_ZOOM_IN => {
                self.settings.font_size = (self.settings.font_size + 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                self.apply_editor_format();
                self.repaint_chrome();
                self.schedule_session_save();
            }
            IDM_VIEW_ZOOM_OUT => {
                self.settings.font_size = (self.settings.font_size - 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                self.apply_editor_format();
                self.repaint_chrome();
                self.schedule_session_save();
            }
            IDM_VIEW_ZOOM_RESET => {
                self.settings.font_size = DEFAULT_FONT_SIZE;
                self.apply_editor_format();
                self.repaint_chrome();
                self.schedule_session_save();
            }
            IDM_VIEW_WRAP => {
                self.settings.word_wrap = !self.settings.word_wrap;
                self.apply_word_wrap();
                self.schedule_session_save();
            }
            IDM_VIEW_LINE_NUMS => {
                self.settings.show_line_numbers = !self.settings.show_line_numbers;
                self.layout_children();
                unsafe { InvalidateRect(self.gutter, null(), 1); }
                self.schedule_session_save();
            }
            IDM_VIEW_STATUS_BAR => {
                self.settings.show_status_bar = !self.settings.show_status_bar;
                self.layout_children();
                self.repaint_chrome();
                self.schedule_session_save();
            }
            IDM_VIEW_ALWAYS_ON_TOP => {
                self.settings.always_on_top = !self.settings.always_on_top;
                self.apply_pin();
                self.set_toast(if self.settings.always_on_top { "Pinned on top" } else { "Unpinned" });
                self.schedule_session_save();
            }
            IDM_VIEW_FONT_MONO => {
                self.settings.proportional_font = false;
                self.apply_editor_format();
                self.schedule_session_save();
            }
            IDM_VIEW_FONT_SANS => {
                self.settings.proportional_font = true;
                self.apply_editor_format();
                self.schedule_session_save();
            }
            IDM_VIEW_THEME_SYS => {
                self.settings.theme = ThemePreference::System;
                self.apply_theme();
                self.schedule_session_save();
            }
            IDM_VIEW_THEME_DARK => {
                self.settings.theme = ThemePreference::Dark;
                self.apply_theme();
                self.schedule_session_save();
            }
            IDM_VIEW_THEME_LIGHT => {
                self.settings.theme = ThemePreference::Light;
                self.apply_theme();
                self.schedule_session_save();
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, x: i32, y: i32) {
        let Some(zone) = self.hit_test(x, y) else {
            return;
        };
        match zone {
            HitZone::MenuFile => self.show_file_menu(),
            HitZone::MenuEdit => self.show_edit_menu(),
            HitZone::MenuView => self.show_view_menu(),
            HitZone::BackdropBtn => self.show_backdrop_menu(),
            HitZone::OpacitySlider => {
                self.dragging_opacity = true;
                unsafe { SetCapture(self.hwnd); }
                self.set_opacity_from_x(x);
            }
            HitZone::PinBtn | HitZone::StatusPin => {
                self.handle_menu_command(IDM_VIEW_ALWAYS_ON_TOP);
            }
            HitZone::Tab(idx) => self.switch_to_tab(idx),
            HitZone::TabClose(idx) => self.close_tab(idx),
            HitZone::NewTabBtn => self.new_tab(),
            HitZone::FindToggleReplace => {
                self.replace_open = !self.replace_open;
                self.layout_children();
                self.repaint_chrome();
            }
            HitZone::FindCase => {
                self.match_case = !self.match_case;
                self.update_find_count();
            }
            HitZone::FindWord => {
                self.whole_word = !self.whole_word;
                self.update_find_count();
            }
            HitZone::FindRegex => {
                self.use_regex = !self.use_regex;
                self.update_find_count();
            }
            HitZone::BannerReload => self.reload_active_tab_from_disk(),
            HitZone::BannerIgnore => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.refresh_disk_stamp();
                }
                self.layout_children();
                self.repaint_chrome();
            }
            HitZone::MiniExit => self.toggle_mini_mode(),
            HitZone::FindPrev => self.find_step(false),
            HitZone::FindNext => self.find_step(true),
            HitZone::FindClose => self.show_find_bar(false, false),
            HitZone::RepOne => self.replace_one(),
            HitZone::RepAll => self.replace_all(),
            HitZone::StatusZoom => self.handle_menu_command(IDM_VIEW_ZOOM_RESET),
            HitZone::StatusEol => {
                self.tabs[self.active_tab].line_ending =
                    self.tabs[self.active_tab].line_ending.toggled();
                let text = self.get_editor_text();
                self.tabs[self.active_tab].update_dirty_from_text(&text);
                self.update_window_title();
                self.repaint_chrome();
                self.schedule_session_save();
            }
            HitZone::StatusEnc => self.show_encoding_menu(),
        }
    }
}

unsafe extern "system" fn gutter_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT {
        let state_ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
        ) as *const AppState;
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if !state_ptr.is_null() {
            let state = &*state_ptr;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let bg_brush = CreateSolidBrush(state.palette.gutter_bg);
            FillRect(hdc, &rc, bg_brush);
            DeleteObject(bg_brush);

            let pen = CreatePen(PS_SOLID as i32, 1, state.palette.divider);
            let old_pen = SelectObject(hdc, pen);
            MoveToEx(hdc, rc.right - 1, 0, null_mut());
            LineTo(hdc, rc.right - 1, rc.bottom);
            SelectObject(hdc, old_pen);
            DeleteObject(pen);

            SelectObject(hdc, state.editor_font);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, state.palette.gutter_text);

            let first_line = SendMessageW(state.editor, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
            let total_lines = (SendMessageW(state.editor, EM_GETLINECOUNT, 0, 0) as i32).max(1);

            let mut line = first_line;
            while line < total_lines {
                let char_idx = SendMessageW(state.editor, EM_LINEINDEX, line as WPARAM, 0);
                if char_idx < 0 {
                    break;
                }
                let pos_packed = SendMessageW(state.editor, EM_POSFROMCHAR, char_idx as WPARAM, 0);
                let y = (pos_packed >> 16) as i16 as i32;
                if y > rc.bottom {
                    break;
                }
                if y >= -30 {
                    let num_w = to_wide(&(line + 1).to_string());
                    let mut lr = RECT {
                        left: 0,
                        top: y,
                        right: rc.right - state.scale(8),
                        bottom: y + state.scale(32),
                    };
                    DrawTextW(hdc, num_w.as_ptr(), -1, &mut lr, DT_RIGHT | DT_TOP | DT_SINGLELINE);
                }
                line += 1;
            }
        }
        EndPaint(hwnd, &ps);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        GWLP_USERDATA,
    ) as *mut AppState;

    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT if !ptr.is_null() => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            (*ptr).paint_chrome(hdc);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_SIZE if !ptr.is_null() => {
            (*ptr).layout_children();
            (*ptr).repaint_chrome();
            return 0;
        }
        WM_MOUSEMOVE if !ptr.is_null() => {
            let state = &mut *ptr;
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                state.tracking_mouse = true;
            }
            if state.dragging_opacity {
                state.set_opacity_from_x(x);
                return 0;
            }
            let new_hover = state.hit_test(x, y);
            if new_hover != state.hover_zone {
                state.hover_zone = new_hover;
                state.repaint_chrome();
            }
            return 0;
        }
        WM_MOUSELEAVE if !ptr.is_null() => {
            let state = &mut *ptr;
            state.tracking_mouse = false;
            if state.hover_zone.is_some() {
                state.hover_zone = None;
                state.repaint_chrome();
            }
            return 0;
        }
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            (*ptr).handle_click(x, y);
            return 0;
        }
        WM_LBUTTONUP if !ptr.is_null() => {
            let state = &mut *ptr;
            if state.dragging_opacity {
                state.dragging_opacity = false;
                ReleaseCapture();
            }
            return 0;
        }
        WM_MBUTTONDOWN if !ptr.is_null() => {
            let state = &mut *ptr;
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let Some(HitZone::Tab(idx) | HitZone::TabClose(idx)) = state.hit_test(x, y) {
                state.close_tab(idx);
            }
            return 0;
        }
        WM_SETTINGCHANGE if !ptr.is_null() => {
            if (*ptr).settings.theme == ThemePreference::System {
                (*ptr).apply_theme();
            }
            return 0;
        }
        WM_ACTIVATE if !ptr.is_null() => {
            if (wparam & 0xFFFF) != 0 {
                (*ptr).check_active_file_external_change();
            }
            return 0;
        }
        WM_TIMER if !ptr.is_null() => {
            let state = &mut *ptr;
            if wparam == TIMER_SAVE_SESSION {
                KillTimer(hwnd, TIMER_SAVE_SESSION);
                state.persist_session_now();
            } else if wparam == TIMER_CLEAR_TOAST {
                KillTimer(hwnd, TIMER_CLEAR_TOAST);
                state.toast_msg = None;
                state.repaint_chrome();
            } else if wparam == TIMER_CHECK_FILES {
                state.check_active_file_external_change();
            }
            return 0;
        }
        WM_DROPFILES if !ptr.is_null() => {
            let state = &mut *ptr;
            let hdrop = wparam as HDROP;
            let count = DragQueryFileW(hdrop, u32::MAX, null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, null_mut(), 0);
                let mut buf = vec![0u16; (len + 1) as usize];
                DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                state.open_path(PathBuf::from(from_wide_slice(&buf)));
            }
            DragFinish(hdrop);
            return 0;
        }
        WM_CTLCOLOREDIT if !ptr.is_null() => {
            let state = &*ptr;
            let hdc = wparam as HDC;
            SetTextColor(hdc, state.palette.text);
            SetBkColor(hdc, state.palette.editor_bg);
            return state.card_edit_brush as LRESULT;
        }
        WM_NOTIFY if !ptr.is_null() => {
            let state = &mut *ptr;
            let hdr = &*(lparam as *const NMHDR);
            if hdr.hwndFrom == state.editor && hdr.code == EN_SELCHANGE {
                state.repaint_chrome();
                InvalidateRect(state.gutter, null(), 1);
                return 0;
            }
        }
        WM_COMMAND if !ptr.is_null() => {
            let state = &mut *ptr;
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == IDC_EDITOR && code == EN_CHANGE {
                state.on_editor_changed();
                return 0;
            }
            if id == IDC_EDITOR && code == EN_VSCROLL_CODE {
                InvalidateRect(state.gutter, null(), 1);
                return 0;
            }
            if id == IDC_FIND_EDIT && code == EN_CHANGE {
                state.update_find_count();
                return 0;
            }
        }
        WM_CLOSE if !ptr.is_null() => {
            (*ptr).persist_session_now();
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn handle_hotkey(state: &mut AppState, msg: &MSG) -> bool {
    let ctrl = unsafe { (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 };
    let shift = unsafe { (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 };
    let alt = unsafe { (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0 };

    if msg.message == WM_MOUSEWHEEL && ctrl {
        let delta = ((msg.wParam >> 16) as i16) as f32;
        if alt {
            let step = if delta > 0.0 { 0.05 } else { -0.05 };
            state.settings.opacity = (state.settings.opacity + step).clamp(MIN_OPACITY, MAX_OPACITY);
            if state.settings.backdrop == BackdropMode::Solid && step < 0.0 {
                state.settings.backdrop = BackdropMode::Acrylic;
                set_window_backdrop(state.hwnd, state.settings.backdrop);
            }
            state.apply_opacity();
            state.schedule_session_save();
        } else {
            let step = if delta > 0.0 { 1.0 } else { -1.0 };
            state.settings.font_size =
                (state.settings.font_size + step).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
            state.apply_editor_format();
            state.repaint_chrome();
            state.schedule_session_save();
        }
        return true;
    }

    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }

    let vk = msg.wParam as u16;
    if vk == VK_F11 {
        state.toggle_mini_mode();
        return true;
    }
    if vk == VK_F5 {
        state.insert_time_date();
        return true;
    }
    if vk == VK_RETURN && !ctrl && !shift && !alt && msg.hwnd == state.editor && state.settings.auto_indent {
        state.handle_auto_indent_enter();
        return true;
    }
    if alt && !ctrl && !shift {
        if vk == VK_UP {
            state.move_lines(true);
            return true;
        }
        if vk == VK_DOWN {
            state.move_lines(false);
            return true;
        }
    }
    if vk == VK_F3 {
        if !state.find_open {
            state.show_find_bar(true, false);
        } else {
            state.find_step(!shift);
        }
        return true;
    }
    if vk == VK_ESCAPE && state.find_open {
        state.show_find_bar(false, false);
        return true;
    }
    if vk == VK_RETURN && msg.hwnd == state.find_edit {
        state.find_step(!shift);
        return true;
    }
    if vk == VK_RETURN && msg.hwnd == state.rep_edit {
        state.replace_one();
        return true;
    }
    if alt && !ctrl && vk == b'Z' as u16 {
        state.handle_menu_command(IDM_VIEW_WRAP);
        return true;
    }
    if ctrl && alt && vk == b'T' as u16 {
        state.handle_menu_command(IDM_VIEW_ALWAYS_ON_TOP);
        return true;
    }
    if ctrl && !alt {
        match vk {
            x if x == b'N' as u16 || x == b'T' as u16 => {
                state.new_tab();
                return true;
            }
            x if x == b'O' as u16 => {
                state.handle_menu_command(IDM_FILE_OPEN);
                return true;
            }
            x if x == b'S' as u16 => {
                state.save_tab(state.active_tab, shift);
                return true;
            }
            x if x == b'W' as u16 => {
                state.close_tab(state.active_tab);
                return true;
            }
            x if x == VK_TAB => {
                if !state.tabs.is_empty() {
                    let next = if shift {
                        (state.active_tab + state.tabs.len() - 1) % state.tabs.len()
                    } else {
                        (state.active_tab + 1) % state.tabs.len()
                    };
                    state.switch_to_tab(next);
                }
                return true;
            }
            x if x == b'F' as u16 => {
                state.show_find_bar(true, false);
                return true;
            }
            x if x == b'H' as u16 => {
                state.show_find_bar(true, true);
                return true;
            }
            x if x == b'G' as u16 => {
                state.goto_line_dialog();
                return true;
            }
            x if x == b'D' as u16 => {
                state.duplicate_lines();
                return true;
            }
            x if x == 0xBB || x == 0x6B => {
                state.handle_menu_command(IDM_VIEW_ZOOM_IN);
                return true;
            }
            x if x == 0xBD || x == 0x6D => {
                state.handle_menu_command(IDM_VIEW_ZOOM_OUT);
                return true;
            }
            x if x == b'0' as u16 || x == 0x60 => {
                state.handle_menu_command(IDM_VIEW_ZOOM_RESET);
                return true;
            }
            _ => {}
        }
    }
    false
}

pub fn run(cli_paths: Vec<PathBuf>) {
    unsafe {
        LoadLibraryW(to_wide("Msftedit.dll").as_ptr());

        let hinst = GetModuleHandleW(null());
        let icon = create_app_icon();

        let gutter_cls = to_wide("RustNotepadGutter");
        let gwc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(gutter_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: gutter_cls.as_ptr(),
        };
        RegisterClassW(&gwc);

        let main_cls = to_wide("RustNotepadMain");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: main_cls.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            main_cls.as_ptr(),
            to_wide("Rust Notepad").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            960,
            660,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let dpi = GetDpiForWindow(hwnd).max(96);
        let ui_font = create_ui_font("Segoe UI", 9.5, dpi, false);
        let ui_font_bold = create_ui_font("Segoe UI", 9.5, dpi, true);
        let ui_font_small = create_ui_font("Segoe UI", 8.5, dpi, false);

        let find_edit = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            hwnd,
            IDC_FIND_EDIT as _,
            hinst,
            null(),
        );
        SendMessageW(find_edit, WM_SETFONT, ui_font as WPARAM, 1);

        let rep_edit = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            hwnd,
            IDC_REP_EDIT as _,
            hinst,
            null(),
        );
        SendMessageW(rep_edit, WM_SETFONT, ui_font as WPARAM, 1);

        let gutter = CreateWindowExW(
            0,
            gutter_cls.as_ptr(),
            null(),
            WS_CHILD,
            0,
            0,
            10,
            10,
            hwnd,
            IDC_GUTTER as _,
            hinst,
            null(),
        );

        let editor = CreateWindowExW(
            0,
            to_wide("RICHEDIT50W").as_ptr(),
            null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | WS_HSCROLL
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_AUTOHSCROLL as u32
                | ES_WANTRETURN as u32
                | ES_NOHIDESEL as u32,
            0,
            0,
            10,
            10,
            hwnd,
            IDC_EDITOR as _,
            hinst,
            null(),
        );
        SendMessageW(editor, EM_EXLIMITTEXT, 0, 0x0400_0000);
        let mask = SendMessageW(editor, EM_GETEVENTMASK, 0, 0);
        SendMessageW(
            editor,
            EM_SETEVENTMASK,
            0,
            mask | (ENM_CHANGE as isize) | (ENM_SELCHANGE as isize) | (ENM_SCROLL as isize),
        );

        let loaded = load_session();
        let mut settings = loaded.settings;
        settings.sanitize();

        let mut state = Box::new(AppState {
            hwnd,
            gutter,
            editor,
            find_edit,
            rep_edit,
            ui_font,
            ui_font_bold,
            ui_font_small,
            editor_font: null_mut(),
            card_edit_brush: null_mut(),
            dpi,
            settings,
            tabs: Vec::new(),
            active_tab: 0,
            next_untitled_num: 1,
            find_open: false,
            replace_open: false,
            match_case: false,
            whole_word: false,
            use_regex: false,
            find_count_text: String::new(),
            find_no_results: false,
            mini_mode: false,
            pre_mini_pin: false,
            hover_zone: None,
            tracking_mouse: false,
            dragging_opacity: false,
            slider_rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            hit_rects: Vec::new(),
            toast_msg: None,
            suppress_change: false,
            dark_mode: true,
            palette: Palette::for_mode(true),
        });

        let state_raw = &mut *state as *mut AppState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_raw as isize);
        SetWindowLongPtrW(gutter, GWLP_USERDATA, state_raw as isize);

        for saved in loaded.tabs {
            if let Some(num) = saved.untitled_number {
                state.next_untitled_num = state.next_untitled_num.max(num + 1);
            }
            if let Some(draft) = saved.unsaved_content {
                let is_dirty = saved.path.is_some() || !draft.is_empty();
                let tab = DocumentTab::from_restored_draft(
                    saved.path,
                    saved.untitled_number,
                    draft,
                    saved.encoding,
                    saved.line_ending,
                    saved.cursor_char,
                    is_dirty,
                );
                state.tabs.push(tab);
            } else if let Some(path) = saved.path {
                if let Ok(bytes) = std::fs::read(&path) {
                    let (text, enc, eol) = decode_bytes(&bytes);
                    let mut tab = DocumentTab::from_file(path, text, enc, eol);
                    tab.cursor_char = saved.cursor_char;
                    state.tabs.push(tab);
                }
            }
        }
        if !state.tabs.is_empty() {
            state.active_tab = loaded.active_tab.min(state.tabs.len() - 1);
        }

        for path in cli_paths {
            let resolved = std::fs::canonicalize(&path).unwrap_or(path);
            if resolved.exists() {
                state.open_path(resolved);
            } else {
                state.tabs.push(DocumentTab::from_file(
                    resolved,
                    String::new(),
                    TextEncoding::Utf8,
                    LineEnding::CrLf,
                ));
                state.active_tab = state.tabs.len() - 1;
            }
        }

        if state.tabs.is_empty() {
            let num = state.next_untitled_num;
            state.next_untitled_num += 1;
            state.tabs.push(DocumentTab::new_untitled(num));
            state.active_tab = 0;
        }

        DragAcceptFiles(hwnd, 1);
        SetTimer(hwnd, TIMER_CHECK_FILES, 2500, None);
        state.apply_theme();
        state.apply_word_wrap();
        state.apply_opacity();
        state.apply_pin();
        state.layout_children();
        state.load_active_tab_into_editor();

        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if !handle_hotkey(&mut state, &msg) {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if !state.ui_font.is_null() { DeleteObject(state.ui_font); }
        if !state.ui_font_bold.is_null() { DeleteObject(state.ui_font_bold); }
        if !state.ui_font_small.is_null() { DeleteObject(state.ui_font_small); }
        if !state.editor_font.is_null() { DeleteObject(state.editor_font); }
        if !state.card_edit_brush.is_null() { DeleteObject(state.card_edit_brush); }
    }
}
