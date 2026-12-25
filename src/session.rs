use serde::{Deserialize, Serialize};

use crate::encoding::{LineEnding, TextEncoding};

pub const DEFAULT_FONT_SIZE: f32 = 11.0; // points (Win32 logical pt)
pub const MIN_FONT_SIZE: f32 = 7.0;
pub const MAX_FONT_SIZE: f32 = 42.0;
pub const DEFAULT_OPACITY: f32 = 0.88;
pub const MIN_OPACITY: f32 = 0.25;
pub const MAX_OPACITY: f32 = 1.0;
pub const MAX_RECENT_FILES: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BackdropMode {
    #[default]
    Acrylic,
    Mica,
    Clear,
    Solid,
}

impl BackdropMode {
    pub const ALL: [BackdropMode; 4] = [
        BackdropMode::Acrylic,
        BackdropMode::Mica,
        BackdropMode::Clear,
        BackdropMode::Solid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BackdropMode::Acrylic => "Acrylic Frosted Glass",
            BackdropMode::Mica => "Mica",
            BackdropMode::Clear => "Clear See-Through",
            BackdropMode::Solid => "Solid",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            BackdropMode::Acrylic => "Acrylic",
            BackdropMode::Mica => "Mica",
            BackdropMode::Clear => "Clear",
            BackdropMode::Solid => "Solid",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub backdrop: BackdropMode,
    pub opacity: f32,
    pub font_size: f32,
    pub proportional_font: bool,
    pub word_wrap: bool,
    pub show_line_numbers: bool,
    pub show_status_bar: bool,
    pub always_on_top: bool,
    pub auto_indent: bool,
    pub recent_files: Vec<std::path::PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            backdrop: BackdropMode::Acrylic,
            opacity: DEFAULT_OPACITY,
            font_size: DEFAULT_FONT_SIZE,
            proportional_font: false,
            word_wrap: true,
            show_line_numbers: false,
            show_status_bar: true,
            always_on_top: false,
            auto_indent: true,
            recent_files: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn sanitize(&mut self) {
        self.opacity = self.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        self.font_size = self.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    pub fn push_recent(&mut self, path: std::path::PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(MAX_RECENT_FILES);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub path: Option<std::path::PathBuf>,
    pub untitled_number: Option<usize>,
    /// Present when the tab is dirty or untitled; omitted for clean file-backed tabs
    /// so we reload fresh bytes from disk on reopen.
    pub unsaved_content: Option<String>,
    #[serde(default)]
    pub encoding: TextEncoding,
    #[serde(default)]
    pub line_ending: LineEnding,
    #[serde(default)]
    pub cursor_char: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionData {
    pub settings: AppSettings,
    pub tabs: Vec<SavedTab>,
    pub active_tab: usize,
}

pub fn session_file_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("RustNotepad")
        .join("session.json")
}

pub fn load_session() -> SessionData {
    let path = session_file_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return SessionData::default();
    };
    let mut data: SessionData = serde_json::from_slice(&bytes).unwrap_or_default();
    data.settings.sanitize();
    data
}

pub fn save_session(data: &SessionData) {
    let path = session_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(json) = serde_json::to_vec_pretty(data) else {
        return;
    };
    let tmp_path = path.with_extension("json.tmp");
    if std::fs::write(&tmp_path, &json).is_ok() && std::fs::rename(&tmp_path, &path).is_err() {
        let _ = std::fs::write(&path, &json);
        let _ = std::fs::remove_file(&tmp_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_json_roundtrip_and_sanitize() {
        let mut settings = AppSettings {
            opacity: 0.05,
            font_size: 200.0,
            theme: ThemePreference::Dark,
            backdrop: BackdropMode::Mica,
            show_line_numbers: true,
            always_on_top: true,
            ..Default::default()
        };
        settings.sanitize();
        assert!((settings.opacity - MIN_OPACITY).abs() < f32::EPSILON);
        assert!((settings.font_size - MAX_FONT_SIZE).abs() < f32::EPSILON);

        let data = SessionData {
            settings,
            tabs: vec![SavedTab {
                path: None,
                untitled_number: Some(2),
                unsaved_content: Some("draft 你好".to_owned()),
                encoding: TextEncoding::Utf8Bom,
                line_ending: LineEnding::Lf,
                cursor_char: 6,
            }],
            active_tab: 0,
        };

        let json = serde_json::to_string(&data).expect("serialize");
        let parsed: SessionData = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.settings.theme, ThemePreference::Dark);
        assert_eq!(parsed.settings.backdrop, BackdropMode::Mica);
        assert!(parsed.settings.always_on_top);
        assert_eq!(parsed.tabs.len(), 1);
        assert_eq!(parsed.tabs[0].unsaved_content.as_deref(), Some("draft 你好"));
        assert_eq!(parsed.tabs[0].encoding, TextEncoding::Utf8Bom);
    }

    #[test]
    fn partial_json_uses_defaults() {
        let parsed: SessionData = serde_json::from_str("{}").expect("deserialize empty");
        assert_eq!(parsed.settings.backdrop, BackdropMode::Acrylic);
        assert!(parsed.settings.word_wrap);
        assert!(!parsed.settings.always_on_top);
        assert!(parsed.tabs.is_empty());
    }
}
