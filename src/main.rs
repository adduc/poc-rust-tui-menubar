//! DOS-style menu bar TUI — proof of concept.
//!
//! File / Edit / View / Help, F10 + Alt+mnemonic to open, arrows to
//! navigate, mouse clicks, shortcuts, checkmarks, disabled items,
//! dropdown popups, a status bar, and an About dialog. The editor
//! behind it is a tiny editable buffer so menu actions are observable;
//! nothing here is meant to be built upon.

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use std::io::{self, Stdout};
use ratatui::backend::CrosstermBackend;

// ---------------------------------------------------------------------------
// Themes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThemeId {
    Dark,
    Blue,
    Mono,
    Green,
}

struct Theme {
    bg: Color,
    fg: Color,
    /// Menu bar band: distinct from `bg` so the bar reads as separate chrome.
    menubar_bg: Color,
    menubar_fg: Color,
    sel_bg: Color,
    sel_fg: Color,
    border: Color,
    /// Separator rules only — intentionally faint.
    muted: Color,
    /// Disabled menu items: dimmer than `fg` but still clearly readable.
    disabled: Color,
}

fn theme(id: ThemeId) -> Theme {
    match id {
        ThemeId::Dark => Theme {
            bg: Color::Rgb(24, 24, 27),
            fg: Color::Rgb(212, 212, 212),
            menubar_bg: Color::Rgb(52, 52, 60),
            menubar_fg: Color::Rgb(235, 235, 240),
            sel_bg: Color::Rgb(56, 95, 160),
            sel_fg: Color::Rgb(240, 240, 240),
            border: Color::Rgb(110, 110, 115),
            muted: Color::Rgb(70, 70, 74),
            disabled: Color::Rgb(145, 145, 150),
        },
        ThemeId::Blue => Theme {
            bg: Color::Blue,
            fg: Color::White,
            menubar_bg: Color::Rgb(0, 70, 140),
            menubar_fg: Color::White,
            sel_bg: Color::White,
            sel_fg: Color::Blue,
            border: Color::LightCyan,
            muted: Color::LightBlue,
            disabled: Color::LightCyan,
        },
        ThemeId::Mono => Theme {
            bg: Color::Black,
            fg: Color::White,
            menubar_bg: Color::Gray,
            menubar_fg: Color::Black,
            sel_bg: Color::White,
            sel_fg: Color::Black,
            border: Color::Gray,
            muted: Color::DarkGray,
            disabled: Color::Gray,
        },
        ThemeId::Green => Theme {
            bg: Color::Black,
            fg: Color::Green,
            menubar_bg: Color::Rgb(0, 65, 28),
            menubar_fg: Color::LightGreen,
            sel_bg: Color::Green,
            sel_fg: Color::Black,
            border: Color::Green,
            muted: Color::DarkGray,
            disabled: Color::Gray,
        },
    }
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    New,
    Open,
    Save,
    SaveAs,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Delete,
    ToggleStatusBar,
    ToggleHelpPanel,
    ToggleWordWrap,
    SetTheme(ThemeId),
    ShowAbout,
    ShowShortcuts,
}

struct Item {
    label: &'static str,
    mnemonic: Option<char>,
    shortcut: Option<&'static str>,
    action: Action,
    enabled: bool,
    /// Some(true) = checked, Some(false) = unchecked, None = plain item.
    checked: Option<bool>,
}

struct Menu {
    title: &'static str,
    mnemonic: char,
    items: Vec<Item>,
}

impl App {
    fn menus(&self) -> Vec<Menu> {
        vec![
            Menu {
                title: "File",
                mnemonic: 'f',
                items: vec![
                    item("New", Some('n'), Some("Ctrl+N"), Action::New, true, None),
                    item("Open...", Some('o'), Some("Ctrl+O"), Action::Open, true, None),
                    sep(),
                    item("Save", Some('s'), Some("Ctrl+S"), Action::Save, true, None),
                    item("Save As...", Some('a'), Some("Ctrl+Shift+S"), Action::SaveAs, true, None),
                    sep(),
                    item("Exit", Some('x'), Some("Alt+X"), Action::Exit, true, None),
                ],
            },
            Menu {
                title: "Edit",
                mnemonic: 'e',
                items: vec![
                    item("Undo", Some('u'), Some("Ctrl+Z"), Action::Undo, !self.undo.is_empty(), None),
                    item("Redo", Some('r'), Some("Ctrl+Y"), Action::Redo, !self.redo.is_empty(), None),
                    sep(),
                    item("Cut", Some('t'), Some("Ctrl+X"), Action::Cut, self.select_all, None),
                    item("Copy", Some('c'), Some("Ctrl+C"), Action::Copy, self.select_all, None),
                    item("Paste", Some('p'), Some("Ctrl+V"), Action::Paste, !self.clipboard.is_empty(), None),
                    sep(),
                    item("Select All", Some('a'), Some("Ctrl+A"), Action::SelectAll, true, None),
                    item("Delete", Some('d'), None, Action::Delete, true, None),
                ],
            },
            Menu {
                title: "View",
                mnemonic: 'v',
                items: vec![
                    item("Status Bar", Some('s'), None, Action::ToggleStatusBar, true, Some(self.show_status_bar)),
                    item("Help Panel", Some('h'), None, Action::ToggleHelpPanel, true, Some(self.show_help_panel)),
                    item("Word Wrap", Some('w'), None, Action::ToggleWordWrap, true, Some(self.word_wrap)),
                    sep(),
                    item("Dark", Some('d'), None, Action::SetTheme(ThemeId::Dark), true, Some(self.theme_id == ThemeId::Dark)),
                    item("Blue", Some('b'), None, Action::SetTheme(ThemeId::Blue), true, Some(self.theme_id == ThemeId::Blue)),
                    item("Monochrome", Some('m'), None, Action::SetTheme(ThemeId::Mono), true, Some(self.theme_id == ThemeId::Mono)),
                    item("Green Phosphor", Some('g'), None, Action::SetTheme(ThemeId::Green), true, Some(self.theme_id == ThemeId::Green)),
                ],
            },
            Menu {
                title: "Help",
                mnemonic: 'h',
                items: vec![
                    item("Index...", Some('i'), Some("F1"), Action::ShowShortcuts, true, None),
                    sep(),
                    item("About...", Some('a'), None, Action::ShowAbout, true, None),
                ],
            },
        ]
    }
}

fn item(label: &'static str, mnemonic: Option<char>, shortcut: Option<&'static str>, action: Action, enabled: bool, checked: Option<bool>) -> Item {
    Item { label, mnemonic, shortcut, action, enabled, checked }
}

/// A separator row: label is the only marker the renderer checks.
fn sep() -> Item {
    Item { label: "-", mnemonic: None, shortcut: None, action: Action::New, enabled: false, checked: None }
}
fn is_sep(it: &Item) -> bool {
    it.label == "-"
}

/// Width of a menu title as rendered on the menu bar (" File ").
fn menu_width(title: &str) -> u16 {
    title.len() as u16 + 2
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Snapshot {
    lines: Vec<String>,
    row: usize,
    col: usize, // char index into lines[row]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuState {
    Closed,
    Open { menu: usize, item: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    None,
    About,
    Shortcuts,
}

struct App {
    lines: Vec<String>,
    row: usize,
    col: usize,
    scroll: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    clipboard: String,
    select_all: bool,
    dirty: bool,
    exit_armed: bool,
    open_index: usize,
    menu: MenuState,
    dialog: Dialog,
    theme_id: ThemeId,
    show_status_bar: bool,
    show_help_panel: bool,
    word_wrap: bool,
    message: String,
    should_quit: bool,
    /// Area drawn last frame, reused for mouse hit-testing.
    area: Rect,
}

const SAMPLE_DOCS: &[&[&str]] = &[
    &[
        "DOS MENUBAR POC",
        "================",
        "",
        "F10 or Alt+F      open the menu bar",
        "Arrow keys       move in an open menu",
        "Enter            choose the highlighted item",
        "Esc              close the menu",
        "Ctrl+N / Ctrl+S  new / save",
        "Ctrl+A           select all, then Cut/Copy",
        "",
        "This area is editable. Type, use Backspace,",
        "and try Edit > Undo.",
    ],
    &[
        "README.TXT",
        "----------",
        "",
        "Second sample document, loaded via File > Open.",
        "Open again to cycle back to the first document.",
    ],
    &[
        "NOTES.TXT",
        "--------",
        "",
        "Third sample document.",
        "File > Exit asks first if the buffer is dirty.",
    ],
];

impl App {
    fn new() -> Self {
        Self {
            lines: SAMPLE_DOCS[0].iter().map(|s| s.to_string()).collect(),
            row: 0,
            col: 0,
            scroll: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: String::new(),
            select_all: false,
            dirty: false,
            exit_armed: false,
            open_index: 0,
            menu: MenuState::Closed,
            dialog: Dialog::None,
            theme_id: ThemeId::Dark,
            show_status_bar: true,
            show_help_panel: true,
            word_wrap: false,
            message: "Ready — press F10 or Alt+F for the menu bar".to_string(),
            should_quit: false,
            area: Rect::default(),
        }
    }

    fn set_message(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
    }

    // ----- buffer helpers -----

    fn snapshot(&self) -> Snapshot {
        Snapshot { lines: self.lines.clone(), row: self.row, col: self.col }
    }

    fn push_undo(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, snap: Snapshot) {
        self.lines = snap.lines;
        self.row = snap.row.min(self.lines.len().saturating_sub(1));
        self.col = snap.col.min(self.lines[self.row].chars().count());
        self.dirty = true;
        self.select_all = false;
    }

    fn cur_line_len(&self) -> usize {
        self.lines.get(self.row).map(|l| l.chars().count()).unwrap_or(0)
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.exit_armed = false;
    }

    // ----- editing -----

    fn insert_char(&mut self, ch: char) {
        if self.select_all {
            self.push_undo();
            self.lines = vec![String::new()];
            self.row = 0;
            self.col = 0;
            self.select_all = false;
        } else {
            self.push_undo();
        }
        let line = &mut self.lines[self.row];
        let byte_idx = line.char_indices().nth(self.col).map(|(i, _)| i).unwrap_or(line.len());
        line.insert(byte_idx, ch);
        self.col += 1;
        self.mark_dirty();
    }

    fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.select_all {
            self.push_undo();
            self.lines = vec![String::new()];
            self.row = 0;
            self.col = 0;
            self.select_all = false;
        } else {
            self.push_undo();
        }
        // Insert at cursor, splitting lines on '\n'.
        let mut parts = text.split('\n').peekable();
        while let Some(part) = parts.next() {
            for ch in part.chars() {
                let line = &mut self.lines[self.row];
                let byte_idx = line.char_indices().nth(self.col).map(|(i, _)| i).unwrap_or(line.len());
                line.insert(byte_idx, ch);
                self.col += 1;
            }
            if parts.peek().is_some() {
                let line = self.lines[self.row].clone();
                let byte_idx = line.char_indices().nth(self.col).map(|(i, _)| i).unwrap_or(line.len());
                let (before, after) = line.split_at(byte_idx);
                self.lines[self.row] = before.to_string();
                self.lines.insert(self.row + 1, after.to_string());
                self.row += 1;
                self.col = 0;
            }
        }
        self.mark_dirty();
    }

    fn newline(&mut self) {
        if self.select_all {
            self.push_undo();
            self.lines = vec![String::new()];
            self.row = 0;
            self.col = 0;
            self.select_all = false;
        } else {
            self.push_undo();
        }
        let line = self.lines[self.row].clone();
        let byte_idx = line.char_indices().nth(self.col).map(|(i, _)| i).unwrap_or(line.len());
        let (before, after) = line.split_at(byte_idx);
        self.lines[self.row] = before.to_string();
        self.lines.insert(self.row + 1, after.to_string());
        self.row += 1;
        self.col = 0;
        self.mark_dirty();
    }

    fn backspace(&mut self) {
        if self.select_all {
            self.push_undo();
            self.lines = vec![String::new()];
            self.row = 0;
            self.col = 0;
            self.select_all = false;
            self.mark_dirty();
            return;
        }
        if self.col > 0 {
            self.push_undo();
            let byte_idx = self.lines[self.row]
                .char_indices()
                .nth(self.col - 1)
                .map(|(i, _)| i + 1)
                .unwrap_or(0);
            self.lines[self.row].remove(byte_idx - 1);
            self.col -= 1;
        } else if self.row > 0 {
            self.push_undo();
            let prev_len = self.lines[self.row - 1].chars().count();
            let cur = self.lines.remove(self.row);
            self.lines[self.row - 1].push_str(&cur);
            self.row -= 1;
            self.col = prev_len;
        } else {
            return;
        }
        self.mark_dirty();
    }

    fn delete_at_cursor(&mut self) {
        if self.select_all {
            self.push_undo();
            self.lines = vec![String::new()];
            self.row = 0;
            self.col = 0;
            self.select_all = false;
            self.mark_dirty();
            return;
        }
        if self.col < self.cur_line_len() {
            self.push_undo();
            let byte_idx = self.lines[self.row]
                .char_indices()
                .nth(self.col)
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.lines[self.row].remove(byte_idx);
            self.mark_dirty();
        }
    }

    fn move_cursor(&mut self, code: KeyCode, page: usize) {
        match code {
            KeyCode::Left => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.cur_line_len();
                }
            }
            KeyCode::Right => {
                if self.col < self.cur_line_len() {
                    self.col += 1;
                } else if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
            }
            KeyCode::Up => {
                if self.row > 0 {
                    self.row -= 1;
                    self.col = self.col.min(self.cur_line_len());
                }
            }
            KeyCode::Down => {
                if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = self.col.min(self.cur_line_len());
                }
            }
            KeyCode::Home => self.col = 0,
            KeyCode::End => self.col = self.cur_line_len(),
            KeyCode::PageUp => {
                self.row = self.row.saturating_sub(page.max(1));
                self.col = self.col.min(self.cur_line_len());
            }
            KeyCode::PageDown => {
                self.row = (self.row + page.max(1)).min(self.lines.len().saturating_sub(1));
                self.col = self.col.min(self.cur_line_len());
            }
            _ => {}
        }
    }

    // ----- actions -----

    fn do_action(&mut self, action: Action) {
        self.menu = MenuState::Closed;
        match action {
            Action::New => {
                self.lines = vec![String::new()];
                self.row = 0;
                self.col = 0;
                self.dirty = false;
                self.select_all = false;
                self.set_message("New document");
            }
            Action::Open => {
                self.open_index = (self.open_index + 1) % SAMPLE_DOCS.len();
                self.lines = SAMPLE_DOCS[self.open_index].iter().map(|s| s.to_string()).collect();
                self.row = 0;
                self.col = 0;
                self.dirty = false;
                self.select_all = false;
                self.set_message(format!(
                    "Opened sample-{}.txt (demo — no file picker)",
                    self.open_index + 1
                ));
            }
            Action::Save => {
                self.dirty = false;
                self.exit_armed = false;
                self.set_message("Saved \"untitled.txt\" (demo — nothing written to disk)");
            }
            Action::SaveAs => {
                self.dirty = false;
                self.exit_armed = false;
                self.set_message("Saved As \"untitled.txt\" (demo — nothing written to disk)");
            }
            Action::Exit => {
                if self.dirty && !self.exit_armed {
                    self.exit_armed = true;
                    self.set_message("Document modified — choose File > Exit again to quit without saving");
                } else {
                    self.should_quit = true;
                }
            }
            Action::Undo => {
                if let Some(prev) = self.undo.pop() {
                    self.redo.push(self.snapshot());
                    self.restore(prev);
                    self.set_message("Undo");
                }
            }
            Action::Redo => {
                if let Some(next) = self.redo.pop() {
                    self.undo.push(self.snapshot());
                    self.restore(next);
                    self.set_message("Redo");
                }
            }
            Action::Cut => {
                if self.select_all {
                    self.clipboard = self.lines.join("\n");
                    self.push_undo();
                    self.lines = vec![String::new()];
                    self.row = 0;
                    self.col = 0;
                    self.select_all = false;
                    self.mark_dirty();
                    self.set_message("Cut selection to clipboard");
                }
            }
            Action::Copy => {
                if self.select_all {
                    self.clipboard = self.lines.join("\n");
                    self.set_message("Copied selection to clipboard");
                }
            }
            Action::Paste => {
                if !self.clipboard.is_empty() {
                    let text = self.clipboard.clone();
                    self.insert_text(&text);
                    self.set_message("Pasted from clipboard");
                }
            }
            Action::SelectAll => {
                self.select_all = !self.select_all;
                self.set_message(if self.select_all { "Selected all" } else { "Selection cleared" });
            }
            Action::Delete => {
                self.delete_at_cursor();
                self.set_message("Delete");
            }
            Action::ToggleStatusBar => {
                self.show_status_bar = !self.show_status_bar;
                self.set_message(format!("Status bar {}", if self.show_status_bar { "shown" } else { "hidden" }));
            }
            Action::ToggleHelpPanel => {
                self.show_help_panel = !self.show_help_panel;
                self.set_message(format!("Help panel {}", if self.show_help_panel { "shown" } else { "hidden" }));
            }
            Action::ToggleWordWrap => {
                self.word_wrap = !self.word_wrap;
                self.set_message(format!("Word wrap {}", if self.word_wrap { "on" } else { "off" }));
            }
            Action::SetTheme(id) => {
                self.theme_id = id;
                self.set_message(format!("Theme: {:?}", id));
            }
            Action::ShowAbout => {
                self.dialog = Dialog::About;
            }
            Action::ShowShortcuts => {
                self.dialog = Dialog::Shortcuts;
            }
        }
    }

    // ----- menu navigation -----

    fn first_enabled(&self, menu_idx: usize) -> Option<usize> {
        self.menus()[menu_idx]
            .items
            .iter()
            .position(|it| !is_sep(it) && it.enabled)
    }

    fn last_enabled(&self, menu_idx: usize) -> Option<usize> {
        self.menus()[menu_idx]
            .items
            .iter()
            .rposition(|it| !is_sep(it) && it.enabled)
    }

    fn open_menu(&mut self, menu_idx: usize) {
        if let Some(item) = self.first_enabled(menu_idx) {
            self.menu = MenuState::Open { menu: menu_idx, item };
        }
    }

    fn move_item(&mut self, delta: i32) {
        if let MenuState::Open { menu, item } = self.menu {
            let items = &self.menus()[menu].items;
            let n = items.len();
            let mut idx = item as i32;
            loop {
                idx = (idx + delta).rem_euclid(n as i32);
                if !is_sep(&items[idx as usize]) && items[idx as usize].enabled {
                    self.menu = MenuState::Open { menu, item: idx as usize };
                    return;
                }
            }
        }
    }

    fn move_menu(&mut self, delta: i32) {
        if let MenuState::Open { menu, .. } = self.menu {
            let count = self.menus().len() as i32;
            let next = (menu as i32 + delta).rem_euclid(count) as usize;
            self.open_menu(next);
        }
    }

    fn activate_current(&mut self) {
        if let MenuState::Open { menu, item } = self.menu {
            let menus = self.menus();
            if let Some(it) = menus[menu].items.get(item) {
                if !is_sep(it) && it.enabled {
                    let action = it.action;
                    self.do_action(action);
                    return;
                }
            }
        }
        self.menu = MenuState::Closed;
    }

    fn menu_index_for_mnemonic(&self, ch: char) -> Option<usize> {
        self.menus()
            .iter()
            .position(|m| m.mnemonic.eq_ignore_ascii_case(&ch))
    }

    fn item_for_mnemonic(&self, menu_idx: usize, ch: char) -> Option<usize> {
        self.menus()[menu_idx]
            .items
            .iter()
            .position(|it| it.mnemonic.is_some_and(|m| m.eq_ignore_ascii_case(&ch)) && !is_sep(it) && it.enabled)
    }
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

fn on_key(app: &mut App, key: KeyEvent) {
    if key.kind != KeyEventKind::Press {
        return;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    // Modal dialog swallows everything except dismiss.
    if app.dialog != Dialog::None {
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char(' ') => app.dialog = Dialog::None,
            _ => {}
        }
        return;
    }

    // Global menu keys work whether a menu is open or not.
    match key.code {
        KeyCode::F(10) => {
            match app.menu {
                MenuState::Closed => app.open_menu(0),
                MenuState::Open { .. } => app.menu = MenuState::Closed,
            }
            return;
        }
        KeyCode::F(1) => {
            app.menu = MenuState::Closed;
            app.dialog = Dialog::Shortcuts;
            return;
        }
        _ => {}
    }

    if alt {
        if let KeyCode::Char(ch) = key.code {
            if let Some(idx) = app.menu_index_for_mnemonic(ch) {
                match app.menu {
                    MenuState::Open { menu, .. } if menu == idx => app.menu = MenuState::Closed,
                    _ => app.open_menu(idx),
                }
            } else if ch.eq_ignore_ascii_case(&'x') {
                app.do_action(Action::Exit);
            }
        }
        return;
    }

    // Menu open: navigation / mnemonics / activation.
    if let MenuState::Open { .. } = app.menu {
        match key.code {
            KeyCode::Esc => app.menu = MenuState::Closed,
            KeyCode::Left => app.move_menu(-1),
            KeyCode::Right => app.move_menu(1),
            KeyCode::Up => app.move_item(-1),
            KeyCode::Down => app.move_item(1),
            KeyCode::Home => {
                if let MenuState::Open { menu, .. } = app.menu {
                    if let Some(item) = app.first_enabled(menu) {
                        app.menu = MenuState::Open { menu, item };
                    }
                }
            }
            KeyCode::End => {
                if let MenuState::Open { menu, .. } = app.menu {
                    if let Some(item) = app.last_enabled(menu) {
                        app.menu = MenuState::Open { menu, item };
                    }
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => app.activate_current(),
            KeyCode::Char(ch) if !ctrl => {
                if let MenuState::Open { menu, .. } = app.menu {
                    if let Some(item) = app.item_for_mnemonic(menu, ch) {
                        app.menu = MenuState::Open { menu, item };
                        app.activate_current();
                    }
                }
            }
            _ => {}
        }
        return;
    }

    // Menu closed: Ctrl shortcuts.
    if ctrl {
        if let KeyCode::Char(ch) = key.code {
            let action = match ch {
                'n' | 'N' => Some(Action::New),
                'o' | 'O' => Some(Action::Open),
                's' | 'S' => Some(Action::Save),
                'z' | 'Z' => Some(Action::Undo),
                'y' | 'Y' => Some(Action::Redo),
                'x' | 'X' => Some(Action::Cut),
                'c' | 'C' => Some(Action::Copy),
                'v' | 'V' => Some(Action::Paste),
                'a' | 'A' => Some(Action::SelectAll),
                'q' | 'Q' => Some(Action::Exit),
                _ => None,
            };
            if let Some(a) = action {
                app.do_action(a);
            }
        }
        return;
    }

    // Plain editing keys.
    match key.code {
        KeyCode::Char(ch) => app.insert_char(ch),
        KeyCode::Enter => app.newline(),
        KeyCode::Backspace => app.backspace(),
        KeyCode::Delete => app.delete_at_cursor(),
        KeyCode::Esc => app.select_all = false,
        KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End
        | KeyCode::PageUp | KeyCode::PageDown => {
            let page = 10;
            app.move_cursor(key.code, page);
        }
        _ => {}
    }
}

/// Which menu title (if any) contains `column` on the menu bar row.
fn menu_at_column(app: &App, area: Rect, column: u16) -> Option<usize> {
    let mut x = area.x;
    for (idx, menu) in app.menus().iter().enumerate() {
        let w = menu_width(menu.title);
        if column >= x && column < x + w {
            return Some(idx);
        }
        x += w;
    }
    None
}

fn on_mouse(app: &mut App, mouse: crossterm::event::MouseEvent, area: Rect, editor: Rect) {
    let is_down = mouse.kind == MouseEventKind::Down(MouseButton::Left);
    let is_drag = mouse.kind == MouseEventKind::Drag(MouseButton::Left);
    let is_up = mouse.kind == MouseEventKind::Up(MouseButton::Left);
    let is_moved = mouse.kind == MouseEventKind::Moved;
    if !is_down && !is_drag && !is_up && !is_moved {
        return;
    }
    if app.dialog != Dialog::None {
        if is_down {
            app.dialog = Dialog::None;
        }
        return;
    }

    // Hover (button up): once a menu is open, moving over another title
    // switches to it, as in GIMP. Moving elsewhere leaves it open.
    if is_moved {
        if matches!(app.menu, MenuState::Open { .. }) && mouse.row == area.y {
            if let Some(idx) = menu_at_column(app, area, mouse.column) {
                if !matches!(app.menu, MenuState::Open { menu, .. } if menu == idx) {
                    app.open_menu(idx);
                }
            }
        }
        return;
    }

    // Held button: dragging across the menu bar switches menus (as in
    // Windows); dragging over a dropdown moves the highlight, and the
    // item activates on release, not on entry.
    if is_drag {
        if !matches!(app.menu, MenuState::Open { .. }) {
            return;
        }
        if mouse.row == area.y {
            if let Some(idx) = menu_at_column(app, area, mouse.column) {
                if !matches!(app.menu, MenuState::Open { menu, .. } if menu == idx) {
                    app.open_menu(idx);
                }
            }
            return;
        }
        if let Some(dropdown) = dropdown_rect(app, area) {
            if mouse.column >= dropdown.x
                && mouse.column < dropdown.x + dropdown.width
                && mouse.row > dropdown.y
                && mouse.row < dropdown.y + dropdown.height
            {
                if let MenuState::Open { menu, .. } = app.menu {
                    let idx = (mouse.row - dropdown.y - 1) as usize;
                    let menus = app.menus();
                    if let Some(it) = menus[menu].items.get(idx) {
                        if !is_sep(it) && it.enabled {
                            app.menu = MenuState::Open { menu, item: idx };
                        }
                    }
                }
            }
        }
        return;
    }

    if is_up {
        // Activate only when released over a dropdown item.
        if let Some(dropdown) = dropdown_rect(app, area) {
            if mouse.column >= dropdown.x
                && mouse.column < dropdown.x + dropdown.width
                && mouse.row > dropdown.y
                && mouse.row < dropdown.y + dropdown.height
            {
                if let MenuState::Open { menu, .. } = app.menu {
                    let idx = (mouse.row - dropdown.y - 1) as usize;
                    let menus = app.menus();
                    if let Some(it) = menus[menu].items.get(idx) {
                        if !is_sep(it) && it.enabled {
                            let action = it.action;
                            app.do_action(action);
                        }
                    }
                }
            }
        }
        return;
    }

    // Menu bar row.
    if mouse.row == area.y {
        if let Some(idx) = menu_at_column(app, area, mouse.column) {
            match app.menu {
                MenuState::Open { menu: m, .. } if m == idx => app.menu = MenuState::Closed,
                _ => app.open_menu(idx),
            }
        } else {
            app.menu = MenuState::Closed;
        }
        return;
    }

    // Dropdown.
    if let Some(dropdown) = dropdown_rect(app, area) {
        if mouse.column >= dropdown.x
            && mouse.column < dropdown.x + dropdown.width
            && mouse.row > dropdown.y
            && mouse.row < dropdown.y + dropdown.height
        {
            if let MenuState::Open { menu, .. } = app.menu {
                let idx = (mouse.row - dropdown.y - 1) as usize;
                let menus = app.menus();
                if let Some(it) = menus[menu].items.get(idx) {
                    if !is_sep(it) && it.enabled {
                        let action = it.action;
                        app.do_action(action);
                        return;
                    }
                }
            }
        }
        app.menu = MenuState::Closed;
        return;
    }

    // Click in the editor: place the cursor.
    let inner = Rect {
        x: editor.x + 1,
        y: editor.y + 1,
        width: editor.width.saturating_sub(2),
        height: editor.height.saturating_sub(2),
    };
    if mouse.column >= inner.x
        && mouse.column < inner.x + inner.width
        && mouse.row >= inner.y
        && mouse.row < inner.y + inner.height
    {
        let row = app.scroll + (mouse.row - inner.y) as usize;
        app.row = row.min(app.lines.len().saturating_sub(1));
        let desired = (mouse.column - inner.x) as usize;
        app.col = desired.min(app.cur_line_len());
        app.select_all = false;
        app.menu = MenuState::Closed;
    }
}

/// Geometry of the open dropdown, shared by rendering and mouse hit-testing.
fn dropdown_rect(app: &App, area: Rect) -> Option<Rect> {
    let MenuState::Open { menu, .. } = app.menu else {
        return None;
    };
    let menus = app.menus();
    let items = &menus[menu].items;
    let max_label = items.iter().map(|it| it.label.len()).max().unwrap_or(0);
    let max_shortcut = items.iter().filter_map(|it| it.shortcut).map(str::len).max().unwrap_or(0);
    // check(1) + space(1) + label + gap(2) + shortcut + border(2) + padding(1)
    let width = (max_label + max_shortcut + 7).max(10) as u16;
    let height = items.len() as u16 + 2; // + borders
    let x = area.x
        + menus[..menu].iter().map(|m| menu_width(m.title)).sum::<u16>();
    Some(Rect {
        x,
        y: area.y + 1,
        width: width.min(area.width.saturating_sub(x)),
        height: height.min(area.height.saturating_sub(area.y + 1)),
    })
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

fn mnemonic_spans(label: &str, mnemonic: Option<char>, style: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut highlighted = false;
    for ch in label.chars() {
        let mut s = Style::new();
        if let Some(m) = mnemonic {
            if !highlighted && ch.eq_ignore_ascii_case(&m) {
                s = s.add_modifier(Modifier::UNDERLINED);
                highlighted = true;
            }
        }
        spans.push(Span::styled(ch.to_string(), style.patch(s)));
    }
    spans
}

fn draw(frame: &mut Frame, app: &mut App) {
    let t = theme(app.theme_id);
    let area = frame.area();
    app.area = area;
    frame.render_widget(Block::default().style(Style::new().bg(t.bg).fg(t.fg)), area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(vec![
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(if app.show_status_bar { 1 } else { 0 }),
        ])
        .split(area);

    // --- menu bar ---
    let menubar_area = chunks[0];
    let mut line = Line::default();
    for (idx, menu) in app.menus().iter().enumerate() {
        let open = matches!(app.menu, MenuState::Open { menu: m, .. } if m == idx);
        let style = if open {
            Style::new().bg(t.sel_bg).fg(t.sel_fg)
        } else {
            Style::new().fg(t.menubar_fg)
        };
        line.push_span(Span::styled(" ", style));
        for span in mnemonic_spans(menu.title, Some(menu.mnemonic), style) {
            line.push_span(span);
        }
        line.push_span(Span::styled(" ", style));
    }
    // Example application name, right-aligned in the otherwise empty
    // remainder of the bar. Skipped when the terminal is too narrow
    // to fit it with a separating space.
    const APP_NAME: &str = "DOS Menubar POC";
    let titles_width: u16 = app.menus().iter().map(|m| menu_width(m.title)).sum();
    if menubar_area.width > titles_width + APP_NAME.len() as u16 + 1 {
        let pad = menubar_area.width - titles_width - APP_NAME.len() as u16 - 1;
        line.push_span(Span::styled(" ".repeat(pad as usize), Style::new().fg(t.menubar_fg)));
        line.push_span(Span::styled(APP_NAME, Style::new().fg(t.menubar_fg)));
        line.push_span(Span::styled(" ", Style::new().fg(t.menubar_fg)));
    }
    // Base style fills the whole row with the bar's own color; spans
    // patch over it (the open menu's selection colors included).
    frame.render_widget(
        Paragraph::new(line).style(Style::new().bg(t.menubar_bg)),
        menubar_area,
    );

    // --- editor (+ optional help panel) ---
    let body = chunks[1];
    let (editor_area, help_area) = if app.show_help_panel && body.width >= 40 {
        let parts = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(10), Constraint::Length(32)])
            .split(body);
        (parts[0], Some(parts[1]))
    } else {
        (body, None)
    };

    // Keep the cursor row visible.
    let inner_h = editor_area.height.saturating_sub(2) as usize;
    if inner_h > 0 {
        if app.row < app.scroll {
            app.scroll = app.row;
        } else if app.row >= app.scroll + inner_h {
            app.scroll = app.row + 1 - inner_h;
        }
    }

    let title = if app.dirty { " untitled.txt * " } else { " untitled.txt " };
    let editor = Paragraph::new(
        app.lines.iter().map(|l| {
                if app.select_all {
                    Line::from(Span::styled(
                        l.clone(),
                        Style::new().bg(t.sel_bg).fg(t.sel_fg),
                    ))
                } else {
                    Line::from(Span::styled(l.clone(), Style::new().fg(t.fg)))
                }
            })
            .collect::<Vec<_>>(),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(t.border))
            .title(title)
            .style(Style::new().bg(t.bg)),
    )
    .scroll((app.scroll as u16, 0));
    let editor = if app.word_wrap {
        editor.wrap(Wrap { trim: true })
    } else {
        editor
    };
    frame.render_widget(editor, editor_area);

    if !app.word_wrap {
        let inner = Rect {
            x: editor_area.x + 1,
            y: editor_area.y + 1,
            width: editor_area.width.saturating_sub(2),
            height: editor_area.height.saturating_sub(2),
        };
        if inner.width > 0 && inner.height > 0 {
            let cy = app.row.saturating_sub(app.scroll);
            if cy < inner.height as usize {
                frame.set_cursor_position((inner.x + app.col as u16, inner.y + cy as u16));
            }
        }
    }

    if let Some(help) = help_area {
        let help_text = [
            "KEYS",
            "----",
            "F10 / Alt+F   menu bar",
            "Arrows        move in menus",
            "Enter         choose item",
            "Esc           close menu",
            "F1            this help",
            "",
            "EDITING",
            "-------",
            "Ctrl+Z / Y    undo / redo",
            "Ctrl+A        select all",
            "Ctrl+C/X/V    copy/cut/paste",
            "Ctrl+N / S    new / save",
            "Ctrl+Q        quit",
            "",
            "Mouse clicks",
            "work on the",
            "menu bar, dropdowns",
            "and editor.",
        ];
        frame.render_widget(
            Paragraph::new(help_text.iter().map(|s| Line::from(*s)).collect::<Vec<_>>())
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::new().fg(t.border))
                        .title(" Help ")
                        .style(Style::new().bg(t.bg).fg(t.fg)),
                )
                .wrap(Wrap { trim: true }),
            help,
        );
    }

    // --- status bar ---
    if app.show_status_bar {
        let status = chunks[2];
        let left = format!(" {} ", app.message);
        let right = " F1 Help  F10 Menu  Ctrl+Q Quit ";
        let pad = status
            .width
            .saturating_sub(left.len() as u16 + right.len() as u16);
        let line = Line::from(vec![
            Span::styled(left, Style::new().bg(t.sel_bg).fg(t.sel_fg)),
            Span::styled(" ".repeat(pad as usize), Style::new().bg(t.bg)),
            Span::styled(right, Style::new().bg(t.sel_bg).fg(t.sel_fg)),
        ]);
        frame.render_widget(Paragraph::new(line), status);
    }

    // --- dropdown ---
    if let MenuState::Open { menu, item: selected } = app.menu {
        if let Some(rect) = dropdown_rect(app, area) {
            let menus = app.menus();
            let inner_w = rect.width.saturating_sub(2) as usize;
            let lines: Vec<Line> = menus[menu]
                .items
                .iter()
                .enumerate()
                .map(|(idx, it)| {
                    if is_sep(it) {
                        return Line::from(Span::styled(
                            "─".repeat(inner_w),
                            Style::new().fg(t.muted),
                        ));
                    }
                    let chosen = idx == selected;
                    let base = if chosen {
                        Style::new().bg(t.sel_bg).fg(t.sel_fg)
                    } else if it.enabled {
                        Style::new().fg(t.fg)
                    } else {
                        Style::new().fg(t.disabled)
                    };
                    let mut spans: Vec<Span> = Vec::new();
                    let check = if it.checked == Some(true) { "✓" } else { " " };
                    spans.push(Span::styled(format!("{check} "), base));
                    if it.enabled {
                        for span in mnemonic_spans(it.label, it.mnemonic, base) {
                            spans.push(span);
                        }
                    } else {
                        spans.push(Span::styled(it.label, base));
                    }
                    if let Some(shortcut) = it.shortcut {
                        let used = 2 + it.label.len() + shortcut.len();
                        let gap = inner_w.saturating_sub(used);
                        spans.push(Span::styled(" ".repeat(gap), base));
                        spans.push(Span::styled(shortcut, base));
                    }
                    Line::from(spans)
                })
                .collect();
            frame.render_widget(
                Paragraph::new(lines)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .border_style(Style::new().fg(t.border))
                            .style(Style::new().bg(t.bg)),
                    )
                    .style(Style::new().bg(t.bg)),
                rect,
            );
        }
    }

    // --- modal dialog ---
    if app.dialog != Dialog::None {
        let (title, body_lines): (&str, Vec<&str>) = match app.dialog {
            Dialog::About => (
                " About ",
                vec![
                    "DOS Menubar POC 0.1.0",
                    "",
                    "A ratatui + crossterm proof of concept.",
                    "File / Edit / View / Help, keyboard and",
                    "mouse, themes, and a tiny editor.",
                    "",
                    "Press Esc or Enter to close.",
                ],
            ),
            Dialog::Shortcuts => (
                " Help Index ",
                vec![
                    "F10 / Alt+F    Open the menu bar",
                    "Alt+E/V/H     Open Edit / View / Help",
                    "Left / Right  Move between menus",
                    "Up / Down     Move within a menu",
                    "Enter         Activate item",
                    "Esc           Close menu / dialog",
                    "F1            This help",
                    "",
                    "Ctrl+N/O/S    New / Open / Save",
                    "Ctrl+Z/Y      Undo / Redo",
                    "Ctrl+A/C/X/V  Select / Copy / Cut / Paste",
                    "Ctrl+Q        Quit",
                ],
            ),
            Dialog::None => unreachable!(),
        };
        let w = 52.min(area.width.saturating_sub(2)).max(10);
        let h = (body_lines.len() as u16 + 2).min(area.height.saturating_sub(2)).max(4);
        let rect = Rect {
            x: area.x + (area.width.saturating_sub(w)) / 2,
            y: area.y + (area.height.saturating_sub(h)) / 2,
            width: w,
            height: h,
        };
        frame.render_widget(Clear, rect);
        frame.render_widget(
            Paragraph::new(body_lines.iter().map(|s| Line::from(*s)).collect::<Vec<_>>())
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::new().fg(t.border))
                        .title(title)
                        .style(Style::new().bg(t.bg).fg(t.fg)),
                )
                .wrap(Wrap { trim: true }),
            rect,
        );
    }
}

// ---------------------------------------------------------------------------
// Main loop
// ---------------------------------------------------------------------------

fn run(mut terminal: Terminal<CrosstermBackend<Stdout>>) -> io::Result<()> {
    let mut app = App::new();
    loop {
        terminal.draw(|frame| draw(frame, &mut app))?;
        if app.should_quit {
            return Ok(());
        }
        match event::read()? {
            Event::Key(key) => on_key(&mut app, key),
            Event::Mouse(mouse) => {
                // Recompute the editor rect the same way draw() does.
                let area = app.area;
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints(vec![
                        Constraint::Length(1),
                        Constraint::Min(3),
                        Constraint::Length(if app.show_status_bar { 1 } else { 0 }),
                    ])
                    .split(area);
                let body = chunks[1];
                let editor = if app.show_help_panel && body.width >= 40 {
                    Layout::default()
                        .direction(Direction::Horizontal)
                        .constraints([Constraint::Min(10), Constraint::Length(32)])
                        .split(body)[0]
                } else {
                    body
                };
                on_mouse(&mut app, mouse, area, editor);
            }
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
}

fn main() -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::event::EnableMouseCapture
    )?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;

    let result = run(terminal);

    disable_raw_mode()?;
    execute!(
        io::stdout(),
        crossterm::terminal::LeaveAlternateScreen,
        crossterm::event::DisableMouseCapture
    )?;
    result
}