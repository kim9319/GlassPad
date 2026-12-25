use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chrono::Local;
use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use crate::encoding::{decode_bytes, encode_text};
use crate::session::{
    load_session, save_session, AppSettings, SavedTab, SessionData, ThemePreference,
    DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MAX_OPACITY, MIN_FONT_SIZE, MIN_OPACITY,
};
use crate::tab::DocumentTab;
use crate::text_ops::{
    char_index_of_line, find_all_matches, find_all_matches_regex, line_col_at_char, line_count,
    line_leading_indent, plan_duplicate_lines, plan_move_lines_down, plan_move_lines_up,
    replace_all_matches, replace_all_matches_regex, word_and_char_counts,
};

struct TabPage {
    tab: DocumentTab,
    scroll: gtk::ScrolledWindow,
    view: gtk::TextView,
    buffer: gtk::TextBuffer,
    label: gtk::Label,
}

struct GtkApp {
    window: gtk::ApplicationWindow,
    header_box: gtk::Box,
    notebook: gtk::Notebook,
    find_box: gtk::Box,
    find_entry: gtk::Entry,
    rep_entry: gtk::Entry,
    rep_row: gtk::Box,
    find_count: gtk::Label,
    banner_box: gtk::Box,
    status_bar: gtk::Box,
    status_left: gtk::Label,
    status_right: gtk::Label,
    pin_btn: gtk::ToggleButton,
    opacity_scale: gtk::Scale,
    opacity_lbl: gtk::Label,
    css_provider: gtk::CssProvider,
    settings: AppSettings,
    pages: Vec<TabPage>,
    next_untitled_num: usize,
    match_case: bool,
    whole_word: bool,
    use_regex: bool,
    mini_mode: bool,
    pre_mini_pin: bool,
}

impl GtkApp {
    fn apply_css(&self) {
        let dark = match self.settings.theme {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::System => true,
        };
        let (bg, chrome, card, border, text, muted, accent) = if dark {
            (
                "#12141a", "#181b22", "#20242e", "#343a48", "#f2f5fa", "#a8b2c2", "#60b2ff",
            )
        } else {
            (
                "#fafcff", "#ecf0f7", "#f6f8fc", "#ced6e2", "#14181f", "#505a6a", "#0067c0",
            )
        };
        let font_family = if self.settings.proportional_font {
            "sans-serif"
        } else {
            "monospace"
        };
        let css = format!(
            "
            window {{ background-color: {chrome}; color: {text}; }}
            .chrome {{ background-color: {chrome}; padding: 4px 8px; border-bottom: 1px solid {border}; }}
            .card {{ background-color: {card}; border: 1px solid {border}; border-radius: 6px; padding: 4px 8px; margin: 4px 8px; }}
            .banner {{ background-color: alpha({accent}, 0.18); border: 1px solid {accent}; border-radius: 6px; padding: 4px 10px; margin: 4px 8px; }}
            .status {{ background-color: {chrome}; color: {muted}; padding: 3px 10px; border-top: 1px solid {border}; font-size: 11px; }}
            textview, textview text {{
                background-color: {bg};
                color: {text};
                font-family: {font_family};
                font-size: {:.0}pt;
            }}
            button {{ background: {card}; color: {text}; border: 1px solid {border}; border-radius: 5px; padding: 2px 8px; }}
            button:checked {{ background: alpha({accent}, 0.25); color: {accent}; border-color: {accent}; font-weight: bold; }}
            entry {{ background: {bg}; color: {text}; border: 1px solid {border}; border-radius: 4px; padding: 2px 6px; }}
            notebook header {{ background-color: {chrome}; }}
            notebook tab {{ background: transparent; color: {muted}; padding: 3px 10px; }}
            notebook tab:checked {{ background: {card}; color: {text}; border-bottom: 2px solid {accent}; }}
            ",
            self.settings.font_size
        );
        let _ = self.css_provider.load_from_data(css.as_bytes());
    }

    fn apply_opacity(&self) {
        let clamped = self.settings.opacity.clamp(MIN_OPACITY, MAX_OPACITY) as f64;
        self.window.set_opacity(clamped);
        self.opacity_lbl
            .set_text(&format!("{:.0}%", self.settings.opacity * 100.0));
    }

    fn apply_pin(&self) {
        self.window.set_keep_above(self.settings.always_on_top);
        self.pin_btn.set_label(if self.settings.always_on_top {
            "Pinned"
        } else {
            "Pin"
        });
    }

    fn active_index(&self) -> Option<usize> {
        self.notebook.current_page().map(|i| i as usize)
    }

    fn buffer_text(buf: &gtk::TextBuffer) -> String {
        let start = buf.start_iter();
        let end = buf.end_iter();
        buf.text(&start, &end, true)
            .map(|g| g.to_string())
            .unwrap_or_default()
    }

    fn update_tab_label(page: &TabPage) {
        let title = if page.tab.is_dirty {
            format!("• {}", page.tab.title())
        } else {
            page.tab.title()
        };
        page.label.set_text(&title);
    }

    fn update_status(&self) {
        let Some(idx) = self.active_index() else {
            return;
        };
        let Some(page) = self.pages.get(idx) else {
            return;
        };
        let text = Self::buffer_text(&page.buffer);
        let insert = page.buffer.iter_at_mark(&page.buffer.get_insert());
        let cursor_c = insert.offset() as usize;
        let (line, col) = line_col_at_char(&text, cursor_c);
        let (chars, words) = word_and_char_counts(&text);
        self.status_left.set_text(&format!(
            "Ln {line}, Col {col}  ·  {chars} chars, {words} words"
        ));
        let zoom = ((self.settings.font_size / DEFAULT_FONT_SIZE) * 100.0).round();
        let pin = if self.settings.always_on_top {
            " · Pin"
        } else {
            ""
        };
        self.status_right.set_text(&format!(
            "{zoom:.0}%  ·  {}  ·  {}  ·  {:.0}%{pin}",
            page.tab.line_ending.short_label(),
            page.tab.encoding.short_label(),
            self.settings.opacity * 100.0
        ));
        let dirty_prefix = if page.tab.is_dirty { "• " } else { "" };
        self.window
            .set_title(&format!("{dirty_prefix}{} — GlassPad", page.tab.title()));
        self.banner_box
            .set_visible(!self.mini_mode && page.tab.external_change_pending);
    }

    fn persist_session(&self) {
        let tabs = self
            .pages
            .iter()
            .map(|p| {
                let text = Self::buffer_text(&p.buffer);
                let cursor_char = p.buffer.iter_at_mark(&p.buffer.get_insert()).offset() as usize;
                let unsaved_content = if p.tab.path.is_none() || p.tab.is_dirty {
                    Some(text)
                } else {
                    None
                };
                SavedTab {
                    path: p.tab.path.clone(),
                    untitled_number: p.tab.untitled_number,
                    unsaved_content,
                    encoding: p.tab.encoding,
                    line_ending: p.tab.line_ending,
                    cursor_char,
                }
            })
            .collect();
        save_session(&SessionData {
            settings: self.settings.clone(),
            tabs,
            active_tab: self.active_index().unwrap_or(0),
        });
    }

    fn compute_matches(&self, text: &str, query: &str) -> Result<Vec<(usize, usize)>, String> {
        if self.use_regex {
            find_all_matches_regex(text, query, self.match_case, self.whole_word)
        } else {
            Ok(find_all_matches(text, query, self.match_case, self.whole_word))
        }
    }

    fn find_step(&self, forward: bool) {
        let Some(idx) = self.active_index() else {
            return;
        };
        let query = self.find_entry.text().to_string();
        if query.is_empty() {
            return;
        }
        let buf = &self.pages[idx].buffer;
        let text = Self::buffer_text(buf);
        let matches = match self.compute_matches(&text, &query) {
            Ok(m) => m,
            Err(_) => {
                self.find_count.set_text("Bad regex");
                return;
            }
        };
        if matches.is_empty() {
            self.find_count.set_text("No results");
            return;
        }
        let cur = buf.iter_at_mark(&buf.get_insert()).offset() as usize;
        let pos = if forward {
            matches.iter().position(|&(s, _)| s > cur).unwrap_or(0)
        } else {
            matches
                .iter()
                .rposition(|&(s, _)| s < cur)
                .unwrap_or(matches.len() - 1)
        };
        let (ms, me) = matches[pos];
        let mut s_it = buf.iter_at_offset(ms as i32);
        let mut e_it = buf.iter_at_offset(me as i32);
        buf.select_range(&s_it, &e_it);
        self.pages[idx]
            .view
            .scroll_to_iter(&mut s_it, 0.15, false, 0.0, 0.5);
        self.find_count
            .set_text(&format!("{} of {}", pos + 1, matches.len()));
        let _ = &mut e_it;
    }

    fn replace_all(&self) {
        let Some(idx) = self.active_index() else {
            return;
        };
        let query = self.find_entry.text().to_string();
        if query.is_empty() {
            return;
        }
        let rep = self.rep_entry.text().to_string();
        let buf = &self.pages[idx].buffer;
        let text = Self::buffer_text(buf);
        let res = if self.use_regex {
            replace_all_matches_regex(&text, &query, &rep, self.match_case, self.whole_word)
        } else {
            Ok(replace_all_matches(&text, &query, &rep, self.match_case, self.whole_word))
        };
        match res {
            Ok((new_text, count)) => {
                if count > 0 {
                    buf.begin_user_action();
                    buf.set_text(&new_text);
                    buf.end_user_action();
                    self.find_count.set_text(&format!("Replaced {count}"));
                } else {
                    self.find_count.set_text("No results");
                }
            }
            Err(_) => self.find_count.set_text("Bad regex"),
        }
    }

    fn toggle_mini_mode(&mut self) {
        self.mini_mode = !self.mini_mode;
        if self.mini_mode {
            self.pre_mini_pin = self.settings.always_on_top;
            self.settings.always_on_top = true;
            self.find_box.set_visible(false);
        } else {
            self.settings.always_on_top = self.pre_mini_pin;
        }
        self.notebook.set_show_tabs(!self.mini_mode);
        self.status_bar.set_visible(self.settings.show_status_bar && !self.mini_mode);
        self.header_box.set_visible(true);
        self.apply_pin();
        self.update_status();
    }

    fn duplicate_lines(&self) {
        let Some(idx) = self.active_index() else {
            return;
        };
        let buf = &self.pages[idx].buffer;
        let text = Self::buffer_text(buf);
        let (s_it, e_it) = buf
            .selection_bounds()
            .unwrap_or_else(|| {
                let c = buf.iter_at_mark(&buf.get_insert());
                (c, c)
            });
        let (rs, re, rep, ns, ne) =
            plan_duplicate_lines(&text, s_it.offset() as usize, e_it.offset() as usize);
        let mut a = buf.iter_at_offset(rs as i32);
        let mut b = buf.iter_at_offset(re as i32);
        buf.begin_user_action();
        buf.delete(&mut a, &mut b);
        buf.insert(&mut a, &rep);
        buf.end_user_action();
        let ns_it = buf.iter_at_offset(ns as i32);
        let ne_it = buf.iter_at_offset(ne as i32);
        buf.select_range(&ns_it, &ne_it);
    }

    fn move_lines(&self, up: bool) {
        let Some(idx) = self.active_index() else {
            return;
        };
        let buf = &self.pages[idx].buffer;
        let text = Self::buffer_text(buf);
        let (s_it, e_it) = buf
            .selection_bounds()
            .unwrap_or_else(|| {
                let c = buf.iter_at_mark(&buf.get_insert());
                (c, c)
            });
        let plan = if up {
            plan_move_lines_up(&text, s_it.offset() as usize, e_it.offset() as usize)
        } else {
            plan_move_lines_down(&text, s_it.offset() as usize, e_it.offset() as usize)
        };
        let Some((rs, re, rep, ns, ne)) = plan else {
            return;
        };
        let mut a = buf.iter_at_offset(rs as i32);
        let mut b = buf.iter_at_offset(re as i32);
        buf.begin_user_action();
        buf.delete(&mut a, &mut b);
        buf.insert(&mut a, &rep);
        buf.end_user_action();
        let ns_it = buf.iter_at_offset(ns as i32);
        let ne_it = buf.iter_at_offset(ne as i32);
        buf.select_range(&ns_it, &ne_it);
    }
}

fn add_tab_page(app_rc: &Rc<RefCell<GtkApp>>, tab: DocumentTab, initial_text: &str) -> u32 {
    let view = gtk::TextView::new();
    let buffer = view.buffer().expect("TextView buffer");
    buffer.set_text(initial_text);
    let cursor = tab.cursor_char.min(initial_text.chars().count());
    let iter = buffer.iter_at_offset(cursor as i32);
    buffer.place_cursor(&iter);

    {
        let app = app_rc.borrow();
        view.set_wrap_mode(if app.settings.word_wrap {
            gtk::WrapMode::WordChar
        } else {
            gtk::WrapMode::None
        });
    }
    view.set_left_margin(14);
    view.set_right_margin(12);
    view.set_top_margin(10);
    view.set_bottom_margin(10);

    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.add(&view);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);

    let label_text = if tab.is_dirty {
        format!("• {}", tab.title())
    } else {
        tab.title()
    };
    let label = gtk::Label::new(Some(&label_text));
    let tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let close_btn = gtk::Button::with_label("×");
    close_btn.set_relief(gtk::ReliefStyle::None);
    tab_box.pack_start(&label, false, false, 0);
    tab_box.pack_start(&close_btn, false, false, 0);
    tab_box.show_all();

    let page_idx = {
        let mut app = app_rc.borrow_mut();
        let idx = app.notebook.append_page(&scroll, Some(&tab_box));
        app.pages.push(TabPage {
            tab,
            scroll: scroll.clone(),
            view: view.clone(),
            buffer: buffer.clone(),
            label,
        });
        scroll.show_all();
        app.notebook.set_current_page(Some(idx));
        idx
    };

    // Track buffer changes & cursor moves
    let app_chg = Rc::clone(app_rc);
    let scroll_ref = scroll.clone();
    buffer.connect_changed(move |b| {
        let mut app = app_chg.borrow_mut();
        if let Some(pos) = app.pages.iter().position(|p| p.scroll == scroll_ref) {
            let txt = GtkApp::buffer_text(b);
            app.pages[pos].tab.update_dirty_from_text(&txt);
            GtkApp::update_tab_label(&app.pages[pos]);
        }
        app.update_status();
    });

    let app_cur = Rc::clone(app_rc);
    buffer.connect_mark_set(move |_, _, _| {
        if let Ok(app) = app_cur.try_borrow() {
            app.update_status();
        }
    });

    // Close tab button
    let app_cls = Rc::clone(app_rc);
    let scroll_cls = scroll.clone();
    close_btn.connect_clicked(move |_| {
        close_tab_by_scroll(&app_cls, &scroll_cls);
    });

    // Auto-Indent on Enter inside TextView
    let app_key = Rc::clone(app_rc);
    let buf_key = buffer.clone();
    view.connect_key_press_event(move |_, ev| {
        let key = ev.keyval();
        let mods = ev.state();
        let no_mods = !mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::MOD1_MASK
                | gdk::ModifierType::SHIFT_MASK,
        );
        if key == gdk::keys::constants::Return && no_mods {
            let auto_indent = app_key.borrow().settings.auto_indent;
            if auto_indent {
                let text = GtkApp::buffer_text(&buf_key);
                let cur = buf_key.iter_at_mark(&buf_key.get_insert()).offset() as usize;
                let indent = line_leading_indent(&text, cur);
                let ins = format!("\n{indent}");
                buf_key.begin_user_action();
                buf_key.insert_at_cursor(&ins);
                buf_key.end_user_action();
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });

    page_idx
}

fn close_tab_by_scroll(app_rc: &Rc<RefCell<GtkApp>>, scroll: &gtk::ScrolledWindow) {
    let idx_opt = app_rc
        .borrow()
        .pages
        .iter()
        .position(|p| &p.scroll == scroll);
    let Some(idx) = idx_opt else {
        return;
    };
    let (is_dirty, title, parent) = {
        let app = app_rc.borrow();
        (
            app.pages[idx].tab.is_dirty,
            app.pages[idx].tab.title(),
            app.window.clone(),
        )
    };
    if is_dirty {
        let dlg = gtk::MessageDialog::new(
            Some(&parent),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Question,
            gtk::ButtonsType::None,
            &format!("Do you want to save changes to \"{title}\"?"),
        );
        dlg.add_button("Save", gtk::ResponseType::Yes);
        dlg.add_button("Don't Save", gtk::ResponseType::No);
        dlg.add_button("Cancel", gtk::ResponseType::Cancel);
        let resp = dlg.run();
        dlg.close();
        match resp {
            gtk::ResponseType::Yes => {
                if !save_tab_at(app_rc, idx, false) {
                    return;
                }
            }
            gtk::ResponseType::No => {}
            _ => return,
        }
    }

    let need_new = {
        let mut app = app_rc.borrow_mut();
        app.pages.remove(idx);
        app.notebook.remove_page(Some(idx as u32));
        app.pages.is_empty()
    };
    if need_new {
        let num = {
            let mut app = app_rc.borrow_mut();
            let n = app.next_untitled_num;
            app.next_untitled_num += 1;
            n
        };
        add_tab_page(app_rc, DocumentTab::new_untitled(num), "");
    }
    app_rc.borrow().update_status();
}

fn open_path(app_rc: &Rc<RefCell<GtkApp>>, path: PathBuf) {
    let canonical = std::fs::canonicalize(&path).unwrap_or(path);
    if let Some(existing) = app_rc.borrow().pages.iter().position(|p| {
        p.tab
            .path
            .as_ref()
            .map(|ep| std::fs::canonicalize(ep).unwrap_or_else(|_| ep.clone()) == canonical)
            .unwrap_or(false)
    }) {
        app_rc.borrow().notebook.set_current_page(Some(existing as u32));
        return;
    }
    if let Ok(bytes) = std::fs::read(&canonical) {
        let (content, enc, eol) = decode_bytes(&bytes);
        let tab = DocumentTab::from_file(canonical.clone(), String::new(), enc, eol);
        add_tab_page(app_rc, tab, &content);
        app_rc.borrow_mut().settings.push_recent(canonical);
        app_rc.borrow().update_status();
    }
}

fn save_tab_at(app_rc: &Rc<RefCell<GtkApp>>, idx: usize, save_as: bool) -> bool {
    let (existing_path, suggested, parent, text, enc, eol) = {
        let app = app_rc.borrow();
        let Some(p) = app.pages.get(idx) else {
            return false;
        };
        (
            p.tab.path.clone(),
            p.tab.title(),
            app.window.clone(),
            GtkApp::buffer_text(&p.buffer),
            p.tab.encoding,
            p.tab.line_ending,
        )
    };
    let path = if !save_as {
        existing_path
    } else {
        None
    }
    .or_else(|| {
        let dlg = gtk::FileChooserDialog::new(
            Some("Save File"),
            Some(&parent),
            gtk::FileChooserAction::Save,
        );
        dlg.add_button("Cancel", gtk::ResponseType::Cancel);
        dlg.add_button("Save", gtk::ResponseType::Accept);
        dlg.set_do_overwrite_confirmation(true);
        dlg.set_current_name(&suggested);
        let chosen = if dlg.run() == gtk::ResponseType::Accept {
            dlg.filename()
        } else {
            None
        };
        dlg.close();
        chosen
    });
    let Some(path) = path else {
        return false;
    };
    let bytes = encode_text(&text, enc, eol);
    if std::fs::write(&path, bytes).is_ok() {
        let mut app = app_rc.borrow_mut();
        if let Some(p) = app.pages.get_mut(idx) {
            p.tab.mark_saved(path.clone(), &text);
            GtkApp::update_tab_label(p);
        }
        app.settings.push_recent(path);
        app.update_status();
        true
    } else {
        false
    }
}

pub fn run(cli_paths: Vec<PathBuf>) {
    let application = gtk::Application::builder()
        .application_id("com.kim9319.glasspad")
        .build();

    application.connect_activate(move |gtk_app| {
        let window = gtk::ApplicationWindow::new(gtk_app);
        window.set_title("GlassPad");
        window.set_default_size(960, 660);

        let css_provider = gtk::CssProvider::new();
        if let Some(screen) = gtk::gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &css_provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let loaded = load_session();
        let mut settings = loaded.settings;
        settings.sanitize();

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.add(&root);

        // Top toolbar
        let header_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header_box.style_context().add_class("chrome");

        let btn_new = gtk::Button::with_label("+");
        let btn_open = gtk::Button::with_label("Open");
        let btn_save = gtk::Button::with_label("Save");
        let btn_find = gtk::Button::with_label("Find");
        let btn_theme = gtk::Button::with_label("Theme");
        let btn_mini = gtk::Button::with_label("Mini (F11)");

        let opacity_scale = gtk::Scale::with_range(
            gtk::Orientation::Horizontal,
            MIN_OPACITY as f64,
            MAX_OPACITY as f64,
            0.01,
        );
        opacity_scale.set_draw_value(false);
        opacity_scale.set_width_request(96);
        opacity_scale.set_value(settings.opacity as f64);
        let opacity_lbl = gtk::Label::new(Some(&format!("{:.0}%", settings.opacity * 100.0)));

        let pin_btn = gtk::ToggleButton::with_label(if settings.always_on_top {
            "Pinned"
        } else {
            "Pin"
        });
        pin_btn.set_active(settings.always_on_top);

        header_box.pack_start(&btn_new, false, false, 0);
        header_box.pack_start(&btn_open, false, false, 0);
        header_box.pack_start(&btn_save, false, false, 0);
        header_box.pack_start(&btn_find, false, false, 0);
        header_box.pack_start(&btn_theme, false, false, 0);
        header_box.pack_end(&pin_btn, false, false, 0);
        header_box.pack_end(&btn_mini, false, false, 0);
        header_box.pack_end(&opacity_lbl, false, false, 2);
        header_box.pack_end(&opacity_scale, false, false, 0);
        root.pack_start(&header_box, false, false, 0);

        // External file-change banner
        let banner_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        banner_box.style_context().add_class("banner");
        let banner_lbl = gtk::Label::new(Some("This file changed outside GlassPad."));
        let btn_reload = gtk::Button::with_label("Reload");
        let btn_ignore = gtk::Button::with_label("Ignore");
        banner_box.pack_start(&banner_lbl, false, false, 0);
        banner_box.pack_end(&btn_ignore, false, false, 0);
        banner_box.pack_end(&btn_reload, false, false, 0);
        banner_box.set_no_show_all(true);
        root.pack_start(&banner_box, false, false, 0);

        // Find & Replace card
        let find_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        find_box.style_context().add_class("card");
        let find_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let find_entry = gtk::Entry::new();
        find_entry.set_placeholder_text(Some("Find..."));
        let btn_case = gtk::ToggleButton::with_label("Aa");
        let btn_word = gtk::ToggleButton::with_label("[ab]");
        let btn_regex = gtk::ToggleButton::with_label(".*");
        let btn_prev = gtk::Button::with_label("▲");
        let btn_next = gtk::Button::with_label("▼");
        let find_count = gtk::Label::new(None);
        let btn_fclose = gtk::Button::with_label("×");
        find_row.pack_start(&find_entry, true, true, 0);
        find_row.pack_start(&btn_case, false, false, 0);
        find_row.pack_start(&btn_word, false, false, 0);
        find_row.pack_start(&btn_regex, false, false, 0);
        find_row.pack_start(&btn_prev, false, false, 0);
        find_row.pack_start(&btn_next, false, false, 0);
        find_row.pack_start(&find_count, false, false, 4);
        find_row.pack_end(&btn_fclose, false, false, 0);

        let rep_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let rep_entry = gtk::Entry::new();
        rep_entry.set_placeholder_text(Some("Replace with..."));
        let btn_rep_all = gtk::Button::with_label("Replace All");
        rep_row.pack_start(&rep_entry, true, true, 0);
        rep_row.pack_start(&btn_rep_all, false, false, 0);

        find_box.pack_start(&find_row, false, false, 0);
        find_box.pack_start(&rep_row, false, false, 0);
        find_box.set_no_show_all(true);
        root.pack_start(&find_box, false, false, 0);

        let notebook = gtk::Notebook::new();
        notebook.set_scrollable(true);
        root.pack_start(&notebook, true, true, 0);

        let status_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        status_bar.style_context().add_class("status");
        let status_left = gtk::Label::new(Some("Ln 1, Col 1"));
        let status_right = gtk::Label::new(None);
        status_bar.pack_start(&status_left, false, false, 0);
        status_bar.pack_end(&status_right, false, false, 0);
        root.pack_start(&status_bar, false, false, 0);

        let app_rc = Rc::new(RefCell::new(GtkApp {
            window: window.clone(),
            header_box,
            notebook: notebook.clone(),
            find_box: find_box.clone(),
            find_entry: find_entry.clone(),
            rep_entry: rep_entry.clone(),
            rep_row: rep_row.clone(),
            find_count,
            banner_box,
            status_bar,
            status_left,
            status_right,
            pin_btn: pin_btn.clone(),
            opacity_scale: opacity_scale.clone(),
            opacity_lbl,
            css_provider,
            settings,
            pages: Vec::new(),
            next_untitled_num: 1,
            match_case: false,
            whole_word: false,
            use_regex: false,
            mini_mode: false,
            pre_mini_pin: false,
        }));

        // Restore session tabs
        for saved in loaded.tabs {
            if let Some(n) = saved.untitled_number {
                let mut a = app_rc.borrow_mut();
                a.next_untitled_num = a.next_untitled_num.max(n + 1);
            }
            if let Some(draft) = saved.unsaved_content {
                let dirty = saved.path.is_some() || !draft.is_empty();
                let tab = DocumentTab::from_restored_draft(
                    saved.path,
                    saved.untitled_number,
                    String::new(),
                    saved.encoding,
                    saved.line_ending,
                    saved.cursor_char,
                    dirty,
                );
                add_tab_page(&app_rc, tab, &draft);
            } else if let Some(path) = saved.path {
                if let Ok(bytes) = std::fs::read(&path) {
                    let (content, enc, eol) = decode_bytes(&bytes);
                    let mut tab = DocumentTab::from_file(path, String::new(), enc, eol);
                    tab.cursor_char = saved.cursor_char;
                    add_tab_page(&app_rc, tab, &content);
                }
            }
        }
        for p in &cli_paths {
            open_path(&app_rc, p.clone());
        }
        if app_rc.borrow().pages.is_empty() {
            let n = {
                let mut a = app_rc.borrow_mut();
                let v = a.next_untitled_num;
                a.next_untitled_num += 1;
                v
            };
            add_tab_page(&app_rc, DocumentTab::new_untitled(n), "");
        } else {
            let active = loaded.active_tab.min(app_rc.borrow().pages.len() - 1) as u32;
            notebook.set_current_page(Some(active));
        }

        // Wire toolbar signals
        {
            let a = Rc::clone(&app_rc);
            btn_new.connect_clicked(move |_| {
                let n = {
                    let mut app = a.borrow_mut();
                    let v = app.next_untitled_num;
                    app.next_untitled_num += 1;
                    v
                };
                add_tab_page(&a, DocumentTab::new_untitled(n), "");
                a.borrow().update_status();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            let w = window.clone();
            btn_open.connect_clicked(move |_| {
                let dlg = gtk::FileChooserDialog::new(
                    Some("Open File"),
                    Some(&w),
                    gtk::FileChooserAction::Open,
                );
                dlg.add_button("Cancel", gtk::ResponseType::Cancel);
                dlg.add_button("Open", gtk::ResponseType::Accept);
                dlg.set_select_multiple(true);
                if dlg.run() == gtk::ResponseType::Accept {
                    for p in dlg.filenames() {
                        open_path(&a, p);
                    }
                }
                dlg.close();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_save.connect_clicked(move |_| {
                if let Some(i) = a.borrow().active_index() {
                    save_tab_at(&a, i, false);
                }
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_find.connect_clicked(move |_| {
                let app = a.borrow();
                let vis = !app.find_box.is_visible();
                app.find_box.set_visible(vis);
                app.rep_row.set_visible(vis);
                if vis {
                    app.find_entry.grab_focus();
                }
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_theme.connect_clicked(move |_| {
                let mut app = a.borrow_mut();
                app.settings.theme = match app.settings.theme {
                    ThemePreference::Dark => ThemePreference::Light,
                    _ => ThemePreference::Dark,
                };
                app.apply_css();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_mini.connect_clicked(move |_| {
                a.borrow_mut().toggle_mini_mode();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            pin_btn.connect_toggled(move |b| {
                let mut app = a.borrow_mut();
                app.settings.always_on_top = b.is_active();
                app.apply_pin();
                app.update_status();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            opacity_scale.connect_value_changed(move |s| {
                let mut app = a.borrow_mut();
                app.settings.opacity = s.value() as f32;
                app.apply_opacity();
                app.update_status();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_case.connect_toggled(move |b| a.borrow_mut().match_case = b.is_active());
        }
        {
            let a = Rc::clone(&app_rc);
            btn_word.connect_toggled(move |b| a.borrow_mut().whole_word = b.is_active());
        }
        {
            let a = Rc::clone(&app_rc);
            btn_regex.connect_toggled(move |b| a.borrow_mut().use_regex = b.is_active());
        }
        {
            let a = Rc::clone(&app_rc);
            btn_prev.connect_clicked(move |_| a.borrow().find_step(false));
        }
        {
            let a = Rc::clone(&app_rc);
            btn_next.connect_clicked(move |_| a.borrow().find_step(true));
        }
        {
            let a = Rc::clone(&app_rc);
            btn_rep_all.connect_clicked(move |_| a.borrow().replace_all());
        }
        {
            let a = Rc::clone(&app_rc);
            btn_fclose.connect_clicked(move |_| a.borrow().find_box.set_visible(false));
        }
        {
            let a = Rc::clone(&app_rc);
            btn_ignore.connect_clicked(move |_| {
                let mut app = a.borrow_mut();
                if let Some(i) = app.active_index() {
                    app.pages[i].tab.refresh_disk_stamp();
                }
                app.update_status();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            btn_reload.connect_clicked(move |_| {
                let mut app = a.borrow_mut();
                let Some(i) = app.active_index() else {
                    return;
                };
                let Some(path) = app.pages[i].tab.path.clone() else {
                    return;
                };
                if let Ok(bytes) = std::fs::read(&path) {
                    let (txt, enc, eol) = decode_bytes(&bytes);
                    app.pages[i].buffer.set_text(&txt);
                    app.pages[i].tab.encoding = enc;
                    app.pages[i].tab.line_ending = eol;
                    app.pages[i].tab.mark_saved_in_place(&txt);
                    GtkApp::update_tab_label(&app.pages[i]);
                }
                app.update_status();
            });
        }
        {
            let a = Rc::clone(&app_rc);
            notebook.connect_switch_page(move |_, _, _| {
                if let Ok(app) = a.try_borrow() {
                    app.update_status();
                }
            });
        }

        // Global shortcuts
        {
            let a = Rc::clone(&app_rc);
            window.connect_key_press_event(move |_, ev| {
                let k = ev.keyval();
                let m = ev.state();
                let ctrl = m.contains(gdk::ModifierType::CONTROL_MASK);
                let shift = m.contains(gdk::ModifierType::SHIFT_MASK);
                let alt = m.contains(gdk::ModifierType::MOD1_MASK);

                if k == gdk::keys::constants::F11 {
                    a.borrow_mut().toggle_mini_mode();
                    return glib::Propagation::Stop;
                }
                if k == gdk::keys::constants::F5 {
                    let stamp = Local::now().format("%H:%M %Y-%m-%d").to_string();
                    let app = a.borrow();
                    if let Some(i) = app.active_index() {
                        app.pages[i].buffer.insert_at_cursor(&stamp);
                    }
                    return glib::Propagation::Stop;
                }
                if k == gdk::keys::constants::F3 {
                    a.borrow().find_step(!shift);
                    return glib::Propagation::Stop;
                }
                if ctrl && alt && k == gdk::keys::constants::t {
                    let app = a.borrow();
                    app.pin_btn.set_active(!app.pin_btn.is_active());
                    return glib::Propagation::Stop;
                }
                if alt && !ctrl && k == gdk::keys::constants::Up {
                    a.borrow().move_lines(true);
                    return glib::Propagation::Stop;
                }
                if alt && !ctrl && k == gdk::keys::constants::Down {
                    a.borrow().move_lines(false);
                    return glib::Propagation::Stop;
                }
                if ctrl && !alt {
                    match k {
                        x if x == gdk::keys::constants::t || x == gdk::keys::constants::n => {
                            let n = {
                                let mut app = a.borrow_mut();
                                let v = app.next_untitled_num;
                                app.next_untitled_num += 1;
                                v
                            };
                            add_tab_page(&a, DocumentTab::new_untitled(n), "");
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::s => {
                            if let Some(i) = a.borrow().active_index() {
                                save_tab_at(&a, i, shift);
                            }
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::w => {
                            let sc = a.borrow().active_index().map(|i| a.borrow().pages[i].scroll.clone());
                            if let Some(s) = sc {
                                close_tab_by_scroll(&a, &s);
                            }
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::d => {
                            a.borrow().duplicate_lines();
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::f || x == gdk::keys::constants::h => {
                            let app = a.borrow();
                            app.find_box.set_visible(true);
                            app.rep_row.set_visible(x == gdk::keys::constants::h);
                            app.find_entry.grab_focus();
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::g => {
                            let app = a.borrow();
                            if let Some(i) = app.active_index() {
                                let buf = &app.pages[i].buffer;
                                let txt = GtkApp::buffer_text(buf);
                                let max_l = line_count(&txt);
                                let cur = char_index_of_line(&txt, 1);
                                let _ = cur;
                                let dlg = gtk::Dialog::with_buttons(
                                    Some("Go to Line"),
                                    Some(&app.window),
                                    gtk::DialogFlags::MODAL,
                                    &[("Go", gtk::ResponseType::Accept), ("Cancel", gtk::ResponseType::Cancel)],
                                );
                                let e = gtk::Entry::new();
                                e.set_placeholder_text(Some(&format!("1–{max_l}")));
                                dlg.content_area().add(&e);
                                dlg.show_all();
                                if dlg.run() == gtk::ResponseType::Accept {
                                    if let Ok(line) = e.text().trim().parse::<usize>() {
                                        let ch = char_index_of_line(&txt, line.clamp(1, max_l));
                                        let mut it = buf.iter_at_offset(ch as i32);
                                        buf.place_cursor(&it);
                                        app.pages[i].view.scroll_to_iter(&mut it, 0.2, false, 0.0, 0.5);
                                    }
                                }
                                dlg.close();
                            }
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::plus || x == gdk::keys::constants::equal => {
                            let mut app = a.borrow_mut();
                            app.settings.font_size = (app.settings.font_size + 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                            app.apply_css();
                            app.update_status();
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::minus => {
                            let mut app = a.borrow_mut();
                            app.settings.font_size = (app.settings.font_size - 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                            app.apply_css();
                            app.update_status();
                            return glib::Propagation::Stop;
                        }
                        x if x == gdk::keys::constants::_0 => {
                            let mut app = a.borrow_mut();
                            app.settings.font_size = DEFAULT_FONT_SIZE;
                            app.apply_css();
                            app.update_status();
                            return glib::Propagation::Stop;
                        }
                        _ => {}
                    }
                }
                if alt && !ctrl && k == gdk::keys::constants::z {
                    let mut app = a.borrow_mut();
                    app.settings.word_wrap = !app.settings.word_wrap;
                    let wm = if app.settings.word_wrap {
                        gtk::WrapMode::WordChar
                    } else {
                        gtk::WrapMode::None
                    };
                    for p in &app.pages {
                        p.view.set_wrap_mode(wm);
                    }
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }

        // Poll external file changes every 2.5s
        {
            let a = Rc::clone(&app_rc);
            glib::timeout_add_local(std::time::Duration::from_millis(2500), move || {
                let mut app = a.borrow_mut();
                if let Some(i) = app.active_index() {
                    if app.pages[i].tab.check_external_change() {
                        app.update_status();
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        // Persist session on close
        {
            let a = Rc::clone(&app_rc);
            window.connect_delete_event(move |_, _| {
                a.borrow().persist_session();
                glib::Propagation::Proceed
            });
        }

        // Show window & apply initial theme/opacity/pin
        {
            let app = app_rc.borrow();
            app.apply_css();
            app.apply_opacity();
            app.apply_pin();
            app.update_status();
        }
        window.show_all();
        // Keep optional bars hidden at launch
        {
            let app = app_rc.borrow();
            app.find_box.set_visible(false);
            app.banner_box.set_visible(false);
        }
    });

    application.run_with_args::<String>(&[]);
}
