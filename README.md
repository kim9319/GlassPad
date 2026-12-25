# GlassPad — Ultra-Lightweight Translucent Notepad in Rust (Windows & Linux)

[![Platform: Windows & Linux](https://img.shields.io/badge/platform-Windows%20%7C%20Arch%20Linux%20%7C%20Linux-0078D4?style=flat-square&logo=linux)](https://github.com/kim9319/GlassPad)
[![CI](https://github.com/kim9319/GlassPad/actions/workflows/ci.yml/badge.svg)](https://github.com/kim9319/GlassPad/actions/workflows/ci.yml)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Private RAM: ~2.9 MB](https://img.shields.io/badge/private%20RAM-~2.9%20MB-2ea44f?style=flat-square)](#performance-benchmarks)
[![Binary Size: 0.79 MB](https://img.shields.io/badge/exe%20size-0.79%20MB-60b2ff?style=flat-square)](#performance-benchmarks)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)

**GlassPad** is a fast, modern, multi-tabbed **notepad replacement for Windows 10/11 and Linux (Arch Linux, Ubuntu, Debian, etc.)** written in **pure Rust** using native OS backends:
- **Windows:** Native Win32 + RichEdit 4.1 (`Msftedit.dll`) — **0.79 MB standalone `.exe`**, **~2.9 MB private RAM**.
- **Linux (Arch / Ubuntu / Debian):** Native GTK 3 (`src/app_gtk.rs`) — lightweight, crisp, no Electron or WebView bloat.

It combines a sleek **translucent dark/light UI** (Acrylic / Mica / Clear / Solid on Windows, RGBA opacity on Linux), **Always-on-Top pinning**, **Mini Scratchpad Mode**, and **Regex Find & Replace**.

No Electron. No WebView2. No OpenGL driver bloat. No installer required.

---
<img width="1458" height="880" alt="image" src="https://github.com/user-attachments/assets/c18cb21d-5b81-49c4-9116-d9e1a5dc1fea" />

---
## GlassPad vs. Windows 11 Notepad

Opening the **exact same file (`words.txt`)** side by side in Windows 11 Task Manager:

![GlassPad vs Windows 11 Notepad RAM comparison](assets/ram-comparison.png)

| Comparison (`words.txt`) | Windows 11 `Notepad.exe` | **GlassPad (`rust-notepad.exe`)** | Winner |
|---|---:|---:|---|
| **Task Manager RAM** | 127.3 MB | **33.4 MB** | **GlassPad — 3.8× less RAM (-73.8%)** |
| **Idle CPU / GPU** | 0% / 0% | **0% / 0%** | Tie |
| **Standalone `.exe` Size** | OS package | **0.79 MB** | **GlassPad** |
| **Translucency & Opacity Slider** | No | **Acrylic / Mica / Clear + 25–100%** | **GlassPad** |
| **Pin on Top (`Ctrl+Alt+T`)** | No | **Yes** | **GlassPad** |
| **Mini Scratchpad Mode (`F11`)** | No | **Yes** | **GlassPad** |
| **Regex Find & Replace (`.*`)** | No | **Yes (`$1` capture groups)** | **GlassPad** |
| **Line Numbers & Auto-Indent** | No | **Yes** | **GlassPad** |
| **Duplicate / Move Lines** | No | **Yes (`Ctrl+D`, `Alt+Up/Down`)** | **GlassPad** |
| **External File-Change Banner** | No | **Yes (`Reload` / `Ignore`)** | **GlassPad** |

> **93.9 MB saved** on a single text file — with more developer & productivity features built in.

---

## Performance Benchmarks

Measured on Windows 11 x64 (`release` build, idle with an open file tab):

| Metric | GPU GUI (`eframe`/`egui` + OpenGL) | **GlassPad (Pure Win32 + RichEdit)** | Improvement |
|---|---:|---:|---:|
| **Private Memory** | 176.02 MB | **2.89 MB** | **60× lower** |
| **Working Set RAM** | 219.25 MB | **19.99 MB** | **11× lower** |
| **Executable Size** | 4.64 MB | **0.79 MB** | **5.9× smaller** |
| **Startup** | OpenGL context init | **Instant native Win32** | Zero GPU overhead |

### Why so light?
- **Custom double-buffered Win32 chrome** — no stock gray Win98 controls, no heavy retained GUI frameworks.
- **Native RichEdit 4.1 (`Msftedit.dll`)** — OS-native ClearType, CJK/Unicode, IME composition, emoji, and multi-level Undo/Redo with **zero bundled font files in RAM**.
- **Zero duplicate text buffers** — the active tab lives directly inside RichEdit; Rust only holds inactive tab text.
- **Lightweight regex** — powered by `regex-lite` instead of heavy Unicode regex tables.

---

## Features

- **Translucent Windows 11 Design**
  - Switch between **Acrylic**, **Mica**, **Clear See-Through**, and **Solid** backdrops.
  - Live **Opacity slider** (`25%–100%`) or `Ctrl+Alt+Scroll`.
  - **System / Dark / Light** theme synced to native Windows 11 titlebars, scrollbars, and popup menus.
- **Pin on Screen & Mini Scratchpad**
  - **Always on Top** (`Pin` button or `Ctrl+Alt+T`) keeps notes visible above other apps even when unfocused.
  - **Mini Scratchpad Mode** (`F11`) collapses menus, tabs, and the status bar into a compact floating sticky-note bar.
- **Multi-Tab Workflow & Auto-Restore**
  - Rounded tab strip with dirty indicator dot, `+` new tab, `×` close, and **middle-click to close**.
  - **Session Auto-Restore** remembers open tabs, unsaved drafts, theme, backdrop, opacity, font size, and pin state in `%APPDATA%\RustNotepad\session.json`.
  - Prompts `Save / Don't Save / Cancel` only when explicitly closing an unsaved tab.
- **Developer-Friendly Plain Text Editing**
  - **Regex Find & Replace** (`Ctrl+F` / `Ctrl+H`) with `.*` toggle, capture groups (`$1`, `$0`), Match Case (`Aa`), Whole Word (`[ab]`), live match count, and inline regex error feedback.
  - **External File-Change Detection** alerts you when an open file changes on disk with one-click **`Reload`** or **`Ignore`**.
  - **Auto-Indent on Enter** preserves leading spaces/tabs (toggleable in `View`).
  - **Duplicate Line** (`Ctrl+D`) and **Move Line Up / Down** (`Alt+Up` / `Alt+Down`).
  - **Go to Line** (`Ctrl+G`), optional wrapped-aware **Line Numbers**, **Word Wrap** (`Alt+Z`), and **Time/Date Stamp** (`F5`).
- **Full Windows Notepad Encoding Compatibility**
  - Auto-detects and saves **UTF-8**, **UTF-8 with BOM**, **UTF-16 LE**, and **UTF-16 BE** (plus BOM-less UTF-16 heuristic & Windows-1252 fallback).
  - Detect and toggle **CRLF** / **LF** line endings right from the status bar.
  - **Drag-and-drop** files from Explorer or pass file paths via CLI (`rust-notepad.exe notes.txt`).

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T` / `Ctrl+N` | New tab |
| `Ctrl+O` | Open file(s) |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As |
| `Ctrl+W` | Close active tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+F` / `Ctrl+H` | Find / Replace (supports Regex `.*`) |
| `F3` / `Shift+F3` | Find next / previous |
| `Ctrl+G` | Go to Line |
| `Ctrl+D` | Duplicate line or selection |
| `Alt+Up` / `Alt+Down` | Move line or selection up / down |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Alt+Z` | Toggle Word Wrap |
| `Ctrl+Alt+T` | Pin / Unpin (Always on Top) |
| `F11` | Toggle Mini Scratchpad Mode |
| `F5` | Insert local Time / Date |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Scroll` | Zoom in / out / reset |
| `Ctrl+Alt+Scroll` | Adjust window opacity |

---

## Download & Run

### Windows (10 / 11 x64)
1. Download **`GlassPad-windows-x64.zip`** from the [Releases](../../releases) page.
2. Extract and run `rust-notepad.exe` — no installation, no runtime dependencies.

### Linux (Arch Linux / Ubuntu / Debian x64)
1. Download **`GlassPad-linux-x64.tar.gz`** from the [Releases](../../releases) page.
2. Extract and run `./glasspad` (requires GTK 3 runtime, pre-installed on most desktops — on Arch: `sudo pacman -S gtk3`).

> All settings and unsaved drafts are stored locally (`%APPDATA%\RustNotepad\session.json` on Windows, `~/.config/RustNotepad/session.json` on Linux). Nothing is ever sent over the network.

---

## Build from Source

### Prerequisites
- **Windows:** Windows 10 or Windows 11 (x64) + [Rust](https://rustup.rs/) (stable)
- **Arch Linux:**
  ```bash
  sudo pacman -S --needed gtk3 pkgconf rust base-devel
  ```
- **Ubuntu / Debian:**
  ```bash
  sudo apt update && sudo apt install -y libgtk-3-dev pkg-config build-essential
  ```
  (plus [Rust](https://rustup.rs/) stable)

### Build & Test
```bash
git clone https://github.com/kim9319/GlassPad.git
cd GlassPad
cargo test
cargo build --release
```

The standalone binary will be generated at:
- **Windows:** `target\release\rust-notepad.exe`
- **Linux:** `target/release/rust-notepad`

---

## Project Structure

```text
src/
├── main.rs        # Platform dispatcher, DPI-aware entry point & CLI file arguments
├── app_win32.rs   # Windows: custom double-buffered Win11 UI, RichEdit host, menus & shortcuts
├── win_util.rs    # Windows: DWM dark mode/backdrops, uxtheme menus & scrollbars, opacity, pin
├── dialogs.rs     # Windows: native Open/Save dialogs, save prompt & themed Go-to-Line modal
├── app_gtk.rs     # Linux (Arch/Ubuntu/Debian): native GTK 3 frontend with matching dark/light UI
├── tab.rs         # Shared: zero-duplication tab state, dirty hashing & external file tracking
├── text_ops.rs    # Shared: Unicode/UTF-16 offsets, Regex Find/Replace, auto-indent & line moves
├── encoding.rs    # Shared: UTF-8 / BOM / UTF-16 LE & BE / Windows-1252 & CRLF/LF codecs
└── session.rs     # Shared: atomic session.json persistence (%APPDATA% / ~/.config)
```

---

## License

Released under the [MIT License](LICENSE).
