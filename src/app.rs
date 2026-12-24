//! What is on view, and what each key does to it. Draws nothing.
//!
//! What reaches outside the app, such as the clipboard, is asked for as an [`Effect`].

use crate::dialogs::{HistoryDialog, OpenDialog, SaveDialog};
use crate::diff::{Comparison, Filter, Pane, State, path_of, summary};
use crate::document::{self, Loaded, Reading};
use crate::graph::Canvas;
use crate::history::{History, Kept, List};
use crate::outline::{Outline, Search, compact};
use crate::source::SourceView;
use crate::text::{Field, counted, printable};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use jsonbro_core::{ClosingLines, CoreError, SearchOptions, SearchScope};
use ratatui::layout::{Position, Rect};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Most steps of a regular expression, about a second. The interface waits for it.
const MAX_SEARCH_WORK: usize = 100_000_000;
/// Longest text to search again on every key. Longer ones wait for Enter.
const MAX_LIVE_SEARCH: usize = 4_000_000;
/// Rows that one turn of the mouse wheel moves.
const WHEEL: isize = 3;

/// Something for the main loop to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Quit,
    /// Put text on the clipboard, and say what it was.
    Copy(String, &'static str),
    /// Read the clipboard and give it to [`App::paste`].
    Paste,
    /// Let the user edit text and give it to [`App::edited`].
    Edit(String, Target),
}

/// Where a document goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The Format and Visual views.
    Document,
    Original,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Format,
    Visual,
    Diff,
}

/// A document in the Format and Visual views.
pub struct Opened {
    pub loaded: Loaded,
    pub text: Outline,
    pub tree: Outline,
    pub canvas: Canvas,
    pub source: SourceView,
    pub search: Option<Search>,
    /// The repair that is selected, while they are listed.
    pub repair: Option<usize>,
}
impl Opened {
    fn new(loaded: Loaded) -> Result<Self, CoreError> {
        Ok(Self {
            text: Outline::new(Rc::clone(&loaded.formatted), ClosingLines::Show)?,
            tree: Outline::new(Rc::clone(&loaded.formatted), ClosingLines::Hide)?,
            canvas: Canvas::default(),
            source: SourceView::default(),
            search: None,
            repair: None,
            loaded,
        })
    }

    /// Where the selected line, or the selected repair, is in the source.
    pub fn source_offset(&self) -> usize {
        match self.repair {
            Some(repair) => self.loaded.repairs[repair].offset,
            None => self.loaded.starts[self.text.cursor] as usize,
        }
    }

    fn select_repair(&mut self, index: usize) -> Result<(), CoreError> {
        let index = index.min(self.loaded.repairs.len() - 1);
        self.repair = Some(index);
        self.text.view.left = 0;
        self.text.go_to(self.loaded.repairs[index].line)
    }
}

/// The line where a search is typed.
pub struct Prompt {
    pub field: Field,
    pub error: Option<String>,
    /// Where the cursor was, to go back to.
    from: usize,
}

/// What is on top of the views and takes the keys.
pub enum Overlay {
    /// The keys, scrolled down by some rows.
    Help(usize),
    Copy,
    Search(Prompt),
    Open(OpenDialog, Target),
    Save(SaveDialog),
    History(HistoryDialog),
}

/// A part of the screen that can be clicked. Drawing notes where they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Mode(Mode),
    Text,
    Source,
    Tree,
    Graph,
    Repairs,
    Side(Pane),
    Changes,
}

/// A line at the bottom that stays until the next key.
pub struct Message {
    pub text: String,
    pub is_error: bool,
}

/// What can be chosen when starting.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub how: Reading,
    pub strict: bool,
    pub graph: bool,
    pub line_numbers: bool,
    pub show_source: bool,
    /// Percent for the source, or the text beside a picture.
    pub split: u16,
    pub search: SearchScope,
    /// Most work for matching two arrays by content.
    pub align_budget: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            how: Reading::default(),
            strict: false,
            graph: false,
            line_numbers: true,
            show_source: false,
            split: 50,
            search: SearchScope::All,
            align_budget: 1_000_000,
        }
    }
}

pub struct App {
    pub mode: Mode,
    pub opened: Option<Opened>,
    pub diff: Comparison,
    pub overlay: Option<Overlay>,
    pub message: Option<Message>,
    pub history: History,
    /// Whether the document is drawn as a graph rather than as a tree.
    pub graph: bool,
    pub line_numbers: bool,
    /// Whether the source is next to the formatted text.
    pub show_source: bool,
    /// Whether the formatted text is next to the picture.
    pub show_text: bool,
    /// Whether only one pane is on view.
    pub maximized: bool,
    pub split: u16,
    pub options: SearchOptions,
    pub zones: Vec<(Rect, Zone)>,
    /// Where the graph was last held by the mouse.
    held: Option<Position>,
    settings: Settings,
    effects: Vec<Effect>,
    /// Whether the last key was refused because changes would be lost.
    warned: bool,
}

impl App {
    pub fn new(settings: Settings, history: History) -> Self {
        Self {
            mode: Mode::Format,
            opened: None,
            diff: Comparison::new(settings.strict, settings.align_budget, settings.how),
            overlay: None,
            message: None,
            history,
            graph: settings.graph,
            line_numbers: settings.line_numbers,
            show_source: settings.show_source,
            show_text: true,
            maximized: false,
            split: settings.split,
            options: SearchOptions {
                scope: settings.search,
                max_work: MAX_SEARCH_WORK,
                ..SearchOptions::default()
            },
            zones: Vec::new(),
            held: None,
            settings,
            effects: Vec::new(),
            warned: false,
        }
    }

    /// Take what is left to do.
    pub fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn say(&mut self, text: impl Into<String>) {
        let text = printable(&text.into());
        let is_error = false;
        self.message = Some(Message { text, is_error });
    }

    pub fn fail(&mut self, text: impl Into<String>) {
        let text = printable(&text.into());
        let is_error = true;
        self.message = Some(Message { text, is_error });
    }

    /// Report a failure of the core, which leaves everything as it was.
    fn check(&mut self, result: Result<(), CoreError>) {
        if let Err(error) = result {
            self.fail(format!("That did not work: {error}"));
        }
    }

    // ----------------------------------------------------------------- loading

    /// Show a document, and remember it unless it comes from the history.
    pub fn show(&mut self, loaded: Loaded, target: Target, remember: bool) {
        let most = self.history.limits.entry_size;
        let kept = remember.then(|| keep(&loaded, most));
        if let Some(path) = loaded.path.clone().filter(|_| remember) {
            self.remember(|history| history.add_file(&path));
        }
        let pane = match target {
            Target::Document => {
                match Opened::new(loaded) {
                    Ok(opened) => self.opened = Some(opened),
                    Err(error) => return self.check(Err(error)),
                }
                if self.mode == Mode::Diff {
                    self.mode = Mode::Format;
                }
                if let Some(kept) = kept {
                    self.remember(|history| history.add(vec![kept]));
                }
                return;
            }
            Target::Original => Pane::Original,
            Target::Modified => Pane::Modified,
        };
        self.mode = Mode::Diff;
        let result = self.diff.set(pane, loaded);
        let failed = result.is_err();
        self.check(result);
        if self.diff.is_ready() {
            self.diff.pane = Pane::Changes;
            if remember && !failed {
                let sides = [&self.diff.original, &self.diff.modified];
                let kept = sides
                    .into_iter()
                    .flatten()
                    .map(|side| keep(&side.loaded, most));
                let kept = kept.collect();
                self.remember(|history| history.add(kept));
            }
        } else {
            // Go on to the side that is still empty.
            self.diff.pane = match self.diff.original {
                None => Pane::Original,
                Some(_) => Pane::Modified,
            };
        }
    }

    pub fn open_file(&mut self, path: &Path, target: Target) {
        match document::open(Some(path), self.settings.how) {
            Ok(loaded) => self.show(loaded, target, true),
            Err(error) => self.fail(capitalized(&error)),
        }
    }

    fn open_text(&mut self, name: &str, text: &str, lines: bool, target: Target, remember: bool) {
        let how = Reading {
            lines,
            ..self.settings.how
        };
        match Loaded::from_bytes(name, text.as_bytes(), how) {
            Ok(loaded) => self.show(loaded, target, remember),
            Err(error) => self.fail(format!("Cannot open this: {error}")),
        }
    }

    /// Text that was pasted, or read from the clipboard.
    pub fn paste(&mut self, text: &str) {
        // Terminals send line breaks as the Enter key would.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let warned = std::mem::take(&mut self.warned);
        self.message = None;
        match &mut self.overlay {
            Some(Overlay::Search(prompt)) => {
                prompt.field.insert(&text);
                return self.search_live();
            }
            Some(Overlay::Open(dialog, _)) => {
                dialog.field.insert(&text);
                return dialog.refresh();
            }
            Some(Overlay::Save(dialog)) => return dialog.field.insert(&text),
            Some(Overlay::History(HistoryDialog {
                renaming: Some(field),
                ..
            })) => return field.insert(&text),
            Some(_) => self.overlay = None,
            None => {}
        }
        if text.trim().is_empty() {
            return self.say("There is no text to paste");
        }
        let target = self.target();
        if target != Target::Original || self.may_lose_changes(warned, "Paste again") {
            self.open_text("pasted", &text, false, target, true);
        }
    }

    /// Text that comes back from the editor.
    pub fn edited(&mut self, text: &str, target: Target) {
        let before = match target {
            Target::Document => self.opened.as_ref().map(|opened| &opened.loaded),
            Target::Original => self.diff.original.as_ref().map(|side| &side.loaded),
            Target::Modified => self.diff.modified.as_ref().map(|side| &side.loaded),
        };
        let name = before.map_or("untitled".into(), |loaded| {
            format!("{} (edited)", loaded.name.trim_end_matches(" (edited)"))
        });
        let lines = before.is_some_and(|loaded| loaded.records.is_some());
        let path = before.and_then(|loaded| loaded.path.clone());
        let unsaved = self.diff.unsaved;
        self.open_text(&name, text, lines, target, true);
        let loaded = match target {
            Target::Document => self.opened.as_mut().map(|opened| &mut opened.loaded),
            Target::Original => self.diff.original.as_mut().map(|side| &mut side.loaded),
            Target::Modified => self.diff.modified.as_mut().map(|side| &mut side.loaded),
        };
        if let Some(loaded) = loaded {
            // Only for suggesting a name to save under. It is no longer what the file holds.
            loaded.path = path;
        }
        self.diff.unsaved = unsaved;
    }

    /// Where a document that is opened now goes.
    fn target(&self) -> Target {
        match (self.mode, self.diff.pane) {
            (Mode::Format | Mode::Visual, _) => Target::Document,
            (Mode::Diff, Pane::Original) => Target::Original,
            (Mode::Diff, Pane::Modified) => Target::Modified,
            (Mode::Diff, Pane::Changes) if self.diff.original.is_none() => Target::Original,
            (Mode::Diff, Pane::Changes) => Target::Modified,
        }
    }

    /// Change the history. Failing to does not get in the way of anything else.
    fn remember(&mut self, change: impl FnOnce(&mut History) -> std::io::Result<()>) {
        if let Err(error) = change(&mut self.history) {
            self.fail(format!("The history was not saved: {error}"));
        }
    }

    /// Whether applied changes are saved, or the user did the same thing twice.
    fn may_lose_changes(&mut self, warned: bool, again: &str) -> bool {
        if !self.diff.unsaved || warned {
            return true;
        }
        self.warned = true;
        self.fail(format!(
            "The applied changes are not saved. {again} to drop them, or w to save"
        ));
        false
    }

    // -------------------------------------------------------------------- keys

    pub fn key(&mut self, key: KeyEvent) {
        self.message = None;
        let warned = std::mem::take(&mut self.warned);
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            self.effects.push(Effect::Quit);
        } else if self.overlay.is_some() {
            self.overlay_key(key, warned);
        } else if !self.view_key(key) {
            self.shared_key(key, warned);
        }
    }

    /// Keys that mean the same in every view.
    fn shared_key(&mut self, key: KeyEvent, warned: bool) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.code == KeyCode::Char('k') {
                self.clear(warned);
            }
            return;
        }
        match key.code {
            KeyCode::Char('q') => {
                if self.may_lose_changes(warned, "Press q again") {
                    self.effects.push(Effect::Quit);
                }
            }
            KeyCode::Char('1') => self.go_to_mode(Mode::Format),
            KeyCode::Char('2') => self.go_to_mode(Mode::Visual),
            KeyCode::Char('3') => self.go_to_mode(Mode::Diff),
            KeyCode::Char('?') => self.overlay = Some(Overlay::Help(0)),
            KeyCode::Char('z') => self.maximized = !self.maximized,
            KeyCode::Char('[') => self.split = self.split.saturating_sub(5).max(20),
            KeyCode::Char(']') => self.split = (self.split + 5).min(80),
            KeyCode::Char('o') => self.ask_for_file(self.target()),
            KeyCode::Char('p') => self.effects.push(Effect::Paste),
            KeyCode::Char('H') => self.open_history(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('w') => self.ask_where_to_save(),
            KeyCode::Char('y') => match self.copies().is_empty() {
                true => self.say("There is nothing to copy yet"),
                false => self.overlay = Some(Overlay::Copy),
            },
            KeyCode::Char('d') if self.mode != Mode::Diff => self.compare_with(warned),
            KeyCode::Char('#') => self.line_numbers = !self.line_numbers,
            _ => {}
        }
    }

    /// Keys of the view. Returns whether it was one.
    fn view_key(&mut self, key: KeyEvent) -> bool {
        let result = match self.mode {
            Mode::Format => match &self.opened {
                Some(Opened {
                    repair: Some(selected),
                    ..
                }) => self.repairs_key(key.code, *selected),
                Some(_) => self.document_key(key),
                None => Ok(false),
            },
            Mode::Visual if self.opened.is_some() => self.document_key(key),
            Mode::Visual => Ok(false),
            Mode::Diff => self.diff_key(key),
        };
        let is_known = !matches!(result, Ok(false));
        self.check(result.map(|_| ()));
        self.sync();
        is_known
    }

    /// Have the text next to the picture show what is selected there.
    fn sync(&mut self) {
        if let (Mode::Visual, Some(opened)) = (self.mode, &mut self.opened)
            && opened.text.node() != Ok(opened.tree.cursor)
        {
            let result = opened.text.go_to(opened.tree.cursor);
            self.check(result);
        }
    }

    fn go_to_mode(&mut self, mode: Mode) {
        if let Some(opened) = &mut self.opened {
            // Both views are about the same node.
            let result = match (self.mode, mode) {
                (Mode::Format | Mode::Diff, Mode::Visual) => opened.tree.go_to(opened.text.cursor),
                _ => Ok(()),
            };
            opened.canvas.follow = true;
            self.check(result);
        }
        self.mode = mode;
        if mode == Mode::Diff && !self.diff.is_ready() && self.diff.pane == Pane::Changes {
            // Start where a document is missing.
            self.diff.pane = match self.diff.original {
                None => Pane::Original,
                Some(_) => Pane::Modified,
            };
        }
        self.frame_graph();
    }

    fn frame_graph(&mut self) {
        if let (Mode::Visual, true, Some(opened)) = (self.mode, self.graph, &mut self.opened) {
            let result = opened.canvas.frame(&mut opened.tree);
            self.check(result);
        }
    }

    /// Keys of the Format and Visual views.
    fn document_key(&mut self, key: KeyEvent) -> Result<bool, CoreError> {
        let is_visual = self.mode == Mode::Visual;
        let Some(opened) = &mut self.opened else {
            return Ok(false);
        };
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            _ if control => {}
            KeyCode::Char('/') => {
                let from = match is_visual {
                    true => opened.tree.cursor,
                    false => opened.text.cursor,
                };
                self.overlay = Some(Overlay::Search(Prompt {
                    field: Field::default(),
                    error: None,
                    from,
                }));
                return Ok(true);
            }
            KeyCode::Char(typed @ ('n' | 'N')) => {
                match &mut opened.search {
                    Some(search) => search.step(typed == 'n'),
                    None => self.say("Press / to search first"),
                }
                return self.show_match().map(|()| true);
            }
            KeyCode::Esc => {
                opened.search = None;
                return Ok(true);
            }
            KeyCode::Char('s') if is_visual => {
                // What is asked for has to be seen.
                self.show_text = std::mem::take(&mut self.maximized) || !self.show_text;
                return Ok(true);
            }
            KeyCode::Char('s') => {
                self.show_source = std::mem::take(&mut self.maximized) || !self.show_source;
                return Ok(true);
            }
            KeyCode::Char('t') if is_visual => {
                self.graph = !self.graph;
                opened.canvas.follow = true;
                self.frame_graph();
                return Ok(true);
            }
            KeyCode::Char('r') if !is_visual => {
                let loaded = &opened.loaded;
                if !loaded.repairs.is_empty() {
                    opened.select_repair(0)?;
                } else if let Some(fault) = &loaded.unlisted {
                    let text = format!("Repaired, but not listed: {fault}");
                    self.say(&text);
                } else {
                    self.say("Nothing was repaired");
                }
                return Ok(true);
            }
            _ => {}
        }
        if is_visual && self.graph {
            return graph_key(opened, key);
        }
        match is_visual {
            true => outline_key(&mut opened.tree, key),
            false => outline_key(&mut opened.text, key),
        }
    }

    fn repairs_key(&mut self, code: KeyCode, selected: usize) -> Result<bool, CoreError> {
        let Some(opened) = &mut self.opened else {
            return Ok(false);
        };
        let to = match code {
            KeyCode::Down | KeyCode::Char('j') => selected + 1,
            KeyCode::Up | KeyCode::Char('k') => selected.saturating_sub(1),
            KeyCode::PageDown => selected + 10,
            KeyCode::PageUp => selected.saturating_sub(10),
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => usize::MAX,
            KeyCode::Char('s') => {
                self.show_source = std::mem::take(&mut self.maximized) || !self.show_source;
                return Ok(true);
            }
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('r') => {
                opened.repair = None;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        opened.select_repair(to).map(|()| true)
    }

    fn diff_key(&mut self, key: KeyEvent) -> Result<bool, CoreError> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && self.diff.pane == Pane::Changes {
            return Ok(false);
        }
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                let panes = [Pane::Original, Pane::Changes, Pane::Modified];
                let at = panes.iter().position(|pane| *pane == self.diff.pane);
                let step = if key.code == KeyCode::Tab { 1 } else { 2 };
                self.diff.pane = panes[(at.unwrap_or(0) + step) % panes.len()];
                return Ok(true);
            }
            KeyCode::Char('S') => {
                self.diff.strict = !self.diff.strict;
                self.diff.compare()?;
                self.say(match self.diff.strict {
                    true => "Strict: what is only in the modified document is left out",
                    false => "Every difference is listed",
                });
                return Ok(true);
            }
            _ => {}
        }
        let side = match self.diff.pane {
            Pane::Original => &mut self.diff.original,
            Pane::Modified => &mut self.diff.modified,
            Pane::Changes => return self.changes_key(key.code),
        };
        match side {
            Some(side) => outline_key(&mut side.outline, key),
            None if key.code == KeyCode::Enter => {
                self.ask_for_file(self.target());
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn changes_key(&mut self, code: KeyCode) -> Result<bool, CoreError> {
        let diff = &mut self.diff;
        if !diff.is_ready() {
            if code == KeyCode::Enter {
                self.ask_for_file(self.target());
                return Ok(true);
            }
            return Ok(false);
        }
        let selected = diff.selected;
        match code {
            KeyCode::Down | KeyCode::Char('j' | 'n') => diff.select(selected + 1)?,
            KeyCode::Up | KeyCode::Char('k' | 'N') => diff.select(selected.saturating_sub(1))?,
            KeyCode::PageDown => diff.select(selected + 10)?,
            KeyCode::PageUp => diff.select(selected.saturating_sub(10))?,
            KeyCode::Home | KeyCode::Char('g') => diff.select(0)?,
            KeyCode::End | KeyCode::Char('G') => diff.select(usize::MAX)?,
            KeyCode::Char('a') | KeyCode::Enter => diff.decide(State::Applied)?,
            KeyCode::Char('x') => diff.decide(State::Rejected)?,
            KeyCode::Char('u') => diff.decide(State::Pending)?,
            KeyCode::Char(all @ ('A' | 'X' | 'U')) if !diff.listed.is_empty() => {
                let (state, what) = match all {
                    'A' => (State::Applied, "Applied"),
                    'X' => (State::Rejected, "Rejected"),
                    _ => (State::Pending, "Took back"),
                };
                diff.decide_all(state)?;
                let count = diff.listed.len();
                self.say(format!("{what} {}", counted(count, "change", "changes")));
            }
            KeyCode::Char('f') | KeyCode::Right | KeyCode::Left => {
                let at = Filter::ALL.iter().position(|filter| *filter == diff.filter);
                let step = if code == KeyCode::Left { 3 } else { 1 };
                diff.list(Filter::ALL[(at.unwrap_or(0) + step) % 4])?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    // ----------------------------------------------------------------- actions

    fn ask_for_file(&mut self, target: Target) {
        // Another window may have opened something since.
        let _ = self.history.refresh();
        self.overlay = Some(Overlay::Open(OpenDialog::new(&self.history), target));
    }

    fn open_history(&mut self) {
        if let Err(error) = self.history.refresh() {
            self.fail(format!("The history cannot be read: {error}"));
        }
        let list = match self.mode {
            Mode::Diff => List::Comparisons,
            _ => List::Documents,
        };
        self.overlay = Some(Overlay::History(HistoryDialog::new(list)));
    }

    /// Take the open document as the original and ask for what to compare it with.
    fn compare_with(&mut self, warned: bool) {
        let Some(opened) = &self.opened else {
            return self.go_to_mode(Mode::Diff);
        };
        let path = opened.loaded.path.clone();
        let name = opened.loaded.name.clone();
        let text = opened.loaded.source.to_utf8_lossy();
        let lines = opened.loaded.records.is_some();
        if !self.may_lose_changes(warned, "Press d again") {
            return;
        }
        self.diff.clear();
        self.open_text(&name, &text, lines, Target::Original, false);
        if let Some(original) = &mut self.diff.original {
            original.loaded.path = path;
            self.ask_for_file(Target::Modified);
        }
    }

    fn clear(&mut self, warned: bool) {
        match self.mode {
            Mode::Format | Mode::Visual => self.opened = None,
            Mode::Diff => {
                let pane = self.diff.pane;
                let is_one = match pane {
                    Pane::Original => self.diff.original.is_some(),
                    Pane::Modified => self.diff.modified.is_some(),
                    Pane::Changes => false,
                };
                // Without the modified document, what was applied is still there.
                if (is_one && pane == Pane::Modified)
                    || self.may_lose_changes(warned, "Press Ctrl+K again")
                {
                    let result = match is_one {
                        true => self.diff.remove(pane),
                        false => {
                            self.diff.clear();
                            Ok(())
                        }
                    };
                    self.check(result);
                }
            }
        }
    }

    fn edit(&mut self) {
        let target = self.target();
        let text = match target {
            Target::Document => self.opened.as_ref().map(|opened| &opened.loaded.source),
            Target::Original => self.diff.original_text(),
            Target::Modified => self.diff.modified.as_ref().map(|side| &side.loaded.source),
        };
        let text = text.map(|text| text.to_utf8_lossy()).unwrap_or_default();
        self.effects.push(Effect::Edit(text, target));
    }

    /// What there is to save: a suggested name and where it came from.
    fn ask_where_to_save(&mut self) {
        let (loaded, what) = match (self.mode, &self.opened, &self.diff.original) {
            (Mode::Diff, _, Some(side)) => (&side.loaded, "merged"),
            (Mode::Format | Mode::Visual, Some(opened), _) => (&opened.loaded, "formatted"),
            _ => return self.say("There is nothing to save yet"),
        };
        let end = match loaded.records {
            Some(_) => "ndjson",
            None => "json",
        };
        let name = format!("{}.{what}.{end}", loaded.stem());
        let dialog = SaveDialog::new(loaded.path.as_deref(), &name);
        self.overlay = Some(Overlay::Save(dialog));
    }

    /// The text to save under a name.
    fn text_to_save(&self, path: &Path) -> Result<String, CoreError> {
        let (records, document) = match (self.mode, &self.opened, &self.diff.original) {
            (Mode::Diff, _, Some(side)) => (side.loaded.records, &side.outline.document),
            (_, Some(opened), _) => (opened.loaded.records, &opened.loaded.formatted),
            _ => return Ok(String::new()),
        };
        // Records were joined to an array to show them. In a file for lines they are lines.
        if records.is_none() || !document::is_line_delimited(path) {
            return Ok(document.text().to_utf8()? + "\n");
        }
        let mut out = String::new();
        let mut line = 1;
        while line < document.line_count().saturating_sub(1) {
            let end = document.line(line)?.fold_end.unwrap_or(line) + 1;
            out += &String::from_utf16_lossy(&compact(document, line..end)?);
            out.push('\n');
            line = end;
        }
        Ok(out)
    }

    /// What can be copied now: a key, a name, and the text.
    pub fn copies(&self) -> Vec<(char, &'static str)> {
        match (self.mode, &self.opened) {
            (Mode::Diff, _) if self.diff.is_ready() => {
                let mut copies = Vec::new();
                if self.diff.current().is_some() {
                    copies.push(('p', "Path"));
                    copies.push(('v', "Values"));
                    copies.push(('c', "List of changes"));
                }
                copies.push(('o', "Original document"));
                copies.push(('m', "Modified document"));
                copies
            }
            (Mode::Diff, _) | (_, None) => Vec::new(),
            _ => vec![
                ('p', "Path"),
                ('v', "Value"),
                ('s', "Name and value"),
                ('a', "Whole document"),
                ('m', "Whole document, minified"),
            ],
        }
    }

    fn copy(&mut self, key: char) -> Result<(), CoreError> {
        let copies = self.copies();
        let Some(&(_, what)) = copies.iter().find(|(name, _)| *name == key) else {
            return Ok(());
        };
        let text = if self.mode == Mode::Diff {
            let side = match key {
                'o' => &self.diff.original,
                _ => &self.diff.modified,
            };
            match (key, self.diff.current(), side) {
                ('p', Some(change), _) => path_of(change),
                ('v', Some(change), _) => summary(&change.change, usize::MAX / 4),
                ('c', ..) => self.diff.report(),
                (_, _, Some(side)) => side.outline.document.text().to_utf8()?,
                _ => return Ok(()),
            }
        } else {
            let Some(opened) = &self.opened else {
                return Ok(());
            };
            let outline = match self.mode {
                Mode::Visual => &opened.tree,
                _ => &opened.text,
            };
            let document = &outline.document;
            match key {
                'p' => outline.path(),
                'v' => document.value_text(outline.node()?)?.to_utf8()?,
                's' => document.subtree_text(outline.node()?)?.to_utf8()?,
                'a' => document.text().to_utf8()?,
                _ => String::from_utf16_lossy(&compact(document, 0..document.line_count())?),
            }
        };
        self.effects.push(Effect::Copy(text, what));
        Ok(())
    }

    // ---------------------------------------------------------------- overlays

    fn overlay_key(&mut self, key: KeyEvent, warned: bool) {
        let Some(overlay) = &mut self.overlay else {
            return;
        };
        if key.code == KeyCode::Esc {
            let renaming = match overlay {
                Overlay::History(dialog) => dialog.renaming.take().is_some(),
                _ => false,
            };
            if let Overlay::Search(prompt) = overlay {
                let from = prompt.from;
                self.cancel_search(from);
            }
            if !renaming {
                self.overlay = None;
            }
            return;
        }
        match overlay {
            Overlay::Help(top) => {
                *top = match key.code {
                    KeyCode::Down | KeyCode::Char('j') => *top + 1,
                    KeyCode::Up | KeyCode::Char('k') => top.saturating_sub(1),
                    KeyCode::PageDown | KeyCode::Char(' ') => *top + 10,
                    KeyCode::PageUp => top.saturating_sub(10),
                    KeyCode::Home | KeyCode::Char('g') => 0,
                    KeyCode::End | KeyCode::Char('G') => usize::MAX,
                    _ => {
                        self.overlay = None;
                        return;
                    }
                }
            }
            Overlay::Copy => {
                self.overlay = None;
                if let KeyCode::Char(key) = key.code {
                    let result = self.copy(key);
                    self.check(result);
                }
            }
            Overlay::Search(_) => self.search_key(key),
            Overlay::Open(dialog, target) => {
                let target = *target;
                if let Some(path) = dialog.key(key)
                    && (target != Target::Original
                        || self.may_lose_changes(warned, "Press Enter again"))
                {
                    self.overlay = None;
                    self.open_file(&path, target);
                }
            }
            Overlay::Save(dialog) => {
                if key.code == KeyCode::Enter {
                    self.save();
                } else {
                    dialog.field.key(key);
                }
            }
            Overlay::History(_) => self.history_key(key, warned),
        }
    }

    fn save(&mut self) {
        let Some(Overlay::Save(dialog)) = &self.overlay else {
            return;
        };
        let text = match self.text_to_save(&dialog.path()) {
            Ok(text) => text,
            Err(error) => return self.check(Err(error)),
        };
        let Some(Overlay::Save(dialog)) = &mut self.overlay else {
            return;
        };
        match dialog.save(&text) {
            Ok(true) => {
                let path = std::path::absolute(dialog.path()).unwrap_or(dialog.path());
                self.overlay = None;
                self.diff.unsaved &= self.mode != Mode::Diff;
                self.say(format!("Saved to {}", crate::files::short(&path)));
            }
            Ok(false) => self.fail("That file exists. Press Enter again to replace it"),
            Err(error) => self.fail(error),
        }
    }

    fn search_key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('r') if control => self.options.regex = !self.options.regex,
            KeyCode::Char('t') if control => self.options.match_case = !self.options.match_case,
            KeyCode::Tab => {
                self.options.scope = match self.options.scope {
                    SearchScope::All => SearchScope::Keys,
                    SearchScope::Keys => SearchScope::Values,
                    SearchScope::Values => SearchScope::All,
                }
            }
            KeyCode::Enter => return self.finish_search(),
            _ => {
                if let Some(Overlay::Search(prompt)) = &mut self.overlay
                    && !prompt.field.key(key)
                {
                    return;
                }
            }
        }
        self.search_live();
    }

    /// Search while typing, unless the document is so long that it would be felt.
    fn search_live(&mut self) {
        let length = |opened: &Opened| opened.loaded.formatted.text().len();
        if self.opened.as_ref().map_or(0, length) <= MAX_LIVE_SEARCH {
            self.run_search();
        }
    }

    /// Search for what is typed. Returns whether it could be searched for.
    fn run_search(&mut self) -> bool {
        let (Some(Overlay::Search(prompt)), Some(opened)) = (&mut self.overlay, &mut self.opened)
        else {
            return false;
        };
        let term = &prompt.field.text;
        let result = Search::run(&opened.loaded.formatted, term, &self.options, prompt.from);
        prompt.error = match &result {
            Ok(None) if !term.is_empty() => Some("Nothing found".into()),
            Ok(_) => None,
            Err(CoreError::Limit(_)) => Some("Takes too long, try a simpler one".into()),
            Err(CoreError::InvalidPattern(why)) => Some(why.clone()),
            Err(error) => Some(error.to_string()),
        };
        let from = prompt.from;
        let is_valid = result.is_ok();
        opened.search = result.unwrap_or_default();
        let result = match opened.search {
            Some(_) => self.show_match(),
            None => self.go_back_to(from),
        };
        self.check(result);
        is_valid
    }

    fn finish_search(&mut self) {
        if !self.run_search() {
            // The term is still there to be corrected.
            return;
        }
        if let Some(Overlay::Search(prompt)) = self.overlay.take()
            && prompt.error.is_some()
        {
            self.say(format!("Nothing found for {}", prompt.field.text));
        }
    }

    fn cancel_search(&mut self, from: usize) {
        if let Some(opened) = &mut self.opened {
            opened.search = None;
        }
        let result = self.go_back_to(from);
        self.check(result);
    }

    fn go_back_to(&mut self, line: usize) -> Result<(), CoreError> {
        let Some(opened) = &mut self.opened else {
            return Ok(());
        };
        if self.mode == Mode::Visual {
            opened.canvas.follow = true;
            opened.tree.go_to(line)?;
        }
        opened.text.go_to(line)
    }

    /// Go to the current match.
    fn show_match(&mut self) -> Result<(), CoreError> {
        let Some(opened) = &mut self.opened else {
            return Ok(());
        };
        let Some(search) = &opened.search else {
            return Ok(());
        };
        let found = &search.matches[search.current];
        if self.mode == Mode::Visual {
            opened.canvas.follow = true;
            opened.tree.go_to(found.line)?;
        }
        opened.text.go_to_match(found)
    }

    fn history_key(&mut self, key: KeyEvent, warned: bool) {
        let Some(Overlay::History(dialog)) = &mut self.overlay else {
            return;
        };
        let (list, selected) = (dialog.list, dialog.selected);
        if let Some(field) = &mut dialog.renaming {
            if key.code == KeyCode::Enter {
                let title = std::mem::take(&mut field.text);
                dialog.renaming = None;
                self.remember(|history| history.rename(list, selected, &title));
            } else {
                field.key(key);
            }
            return;
        }
        let count = dialog.len(&self.history);
        let last = count.saturating_sub(1);
        let clearing = std::mem::take(&mut dialog.clearing);
        match key.code {
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => dialog.step(true),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => dialog.step(false),
            KeyCode::Down | KeyCode::Char('j') => dialog.selected = (selected + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => dialog.selected = selected.saturating_sub(1),
            KeyCode::PageDown => dialog.selected = (selected + 10).min(last),
            KeyCode::PageUp => dialog.selected = selected.saturating_sub(10),
            KeyCode::Home | KeyCode::Char('g') => dialog.selected = 0,
            KeyCode::End | KeyCode::Char('G') => dialog.selected = last,
            KeyCode::Char('q') => self.overlay = None,
            _ if count == 0 => {}
            KeyCode::Enter => self.open_from_history(list, selected, warned),
            KeyCode::Char(' ') => {
                if !dialog.marked.remove(&selected) {
                    dialog.marked.insert(selected);
                }
                dialog.selected = (selected + 1).min(last);
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                let chosen = dialog.chosen();
                dialog.marked.clear();
                dialog.selected = selected.min(last.saturating_sub(chosen.len()));
                self.remember(|history| history.remove(list, &chosen));
            }
            KeyCode::Char('X') if clearing => {
                *dialog = HistoryDialog::new(list);
                let all: Vec<usize> = (0..count).collect();
                self.remember(|history| history.remove(list, &all));
            }
            KeyCode::Char('X') => {
                dialog.clearing = true;
                self.fail("This removes the whole list. Press X again to go on");
            }
            KeyCode::Char('r') if list != List::Files => {
                let title = self.history.lists.entries(list)[selected].title.clone();
                dialog.renaming = Some(Field::new(title.unwrap_or_default()));
            }
            KeyCode::Char('p') if list != List::Files => match self.history.pin(list, selected) {
                Ok(true) => {}
                Ok(false) => self.say("Ten entries are pinned already"),
                Err(error) => self.fail(format!("The history was not saved: {error}")),
            },
            _ => {}
        }
    }

    fn open_from_history(&mut self, list: List, position: usize, warned: bool) {
        if list == List::Files {
            let path = self.history.lists.files[position].path.clone();
            let target = self.target();
            if target != Target::Original || self.may_lose_changes(warned, "Press Enter again") {
                self.overlay = None;
                self.open_file(&path, target);
            }
            return;
        }
        let entry = self.history.lists.entries(list)[position].clone();
        let targets = match list {
            List::Comparisons => &[Target::Original, Target::Modified][..],
            _ => &[Target::Document],
        };
        if targets.len() > 1 && !self.may_lose_changes(warned, "Press Enter again") {
            return;
        }
        self.overlay = None;
        if targets.len() > 1 {
            self.diff.clear();
        }
        for (kept, &target) in entry.documents.iter().zip(targets) {
            self.open_text(&kept.name, &kept.text, kept.lines, target, false);
        }
        if entry.documents.iter().any(Kept::is_cut) {
            self.fail("Only the start of this was kept");
        }
    }

    // ------------------------------------------------------------------- mouse

    pub fn mouse(&mut self, event: MouseEvent) {
        let at = Position::new(event.column, event.row);
        if self.overlay.is_some() {
            // Lists on top follow the wheel. The rest is for the keyboard.
            let code = match event.kind {
                MouseEventKind::ScrollDown => KeyCode::Down,
                MouseEventKind::ScrollUp => KeyCode::Up,
                _ => return,
            };
            if let Some(Overlay::Open(..) | Overlay::History(_) | Overlay::Help(_)) = self.overlay {
                self.key(KeyEvent::from(code));
            }
            return;
        }
        if let (MouseEventKind::Drag(_), Some(from)) = (event.kind, self.held) {
            let distance = |from: u16, to: u16| i32::from(from) - i32::from(to);
            self.held = Some(at);
            return self.pan(distance(from.x, at.x), distance(from.y, at.y));
        }
        self.held = None;
        let zones = self.zones.iter().rev();
        let Some((area, zone)) = zones.copied().find(|(area, _)| area.contains(at)) else {
            return;
        };
        let row = usize::from(at.y - area.y);
        let result = match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.message = None;
                self.held = (zone == Zone::Graph).then_some(at);
                self.click(zone, at, row)
            }
            MouseEventKind::ScrollDown => self.wheel(zone, WHEEL),
            MouseEventKind::ScrollUp => self.wheel(zone, -WHEEL),
            MouseEventKind::ScrollLeft if zone == Zone::Graph => {
                self.pan(-2 * WHEEL as i32, 0);
                Ok(())
            }
            MouseEventKind::ScrollRight if zone == Zone::Graph => {
                self.pan(2 * WHEEL as i32, 0);
                Ok(())
            }
            _ => return,
        };
        self.check(result);
        self.sync();
    }

    fn pan(&mut self, columns: i32, rows: i32) {
        if let Some(opened) = &mut self.opened {
            opened.canvas.pan(columns, rows);
        }
    }

    fn click(&mut self, zone: Zone, at: Position, row: usize) -> Result<(), CoreError> {
        match zone {
            Zone::Mode(mode) => {
                self.go_to_mode(mode);
                return Ok(());
            }
            Zone::Changes => {
                self.diff.pane = Pane::Changes;
                // The first one on view is only known by what is drawn.
                let first = first_on_view(self.diff.selected, self.area_of(zone));
                if first + row < self.diff.listed.len() {
                    self.diff.select(first + row)?;
                }
                return Ok(());
            }
            Zone::Side(pane) => {
                self.diff.pane = pane;
                let side = match pane {
                    Pane::Original => &mut self.diff.original,
                    _ => &mut self.diff.modified,
                };
                return side
                    .as_mut()
                    .map_or(Ok(()), |side| pick(&mut side.outline, row));
            }
            _ => {}
        }
        let height = self.area_of(zone);
        let Some(opened) = &mut self.opened else {
            return Ok(());
        };
        match zone {
            Zone::Text if self.mode == Mode::Visual => {
                pick(&mut opened.text, row)?;
                opened.canvas.follow = true;
                opened.tree.go_to(opened.text.cursor)
            }
            Zone::Text => pick(&mut opened.text, row),
            Zone::Tree => pick(&mut opened.tree, row),
            Zone::Source => {
                let Some(offset) = opened.source.offset_at(row) else {
                    return Ok(());
                };
                let starts = &opened.loaded.starts;
                let line = starts.partition_point(|&start| (start as usize) < offset);
                opened.repair = None;
                opened.text.go_to(line.min(starts.len() - 1))
            }
            Zone::Graph => match opened.canvas.line_at(at) {
                // A click on what is selected already opens or closes it.
                Some(line) if line == opened.tree.cursor => opened.tree.toggle(),
                Some(line) => {
                    opened.tree.cursor = line;
                    Ok(())
                }
                None => Ok(()),
            },
            Zone::Repairs => {
                let first = first_on_view(opened.repair.unwrap_or(0), height);
                match first + row < opened.loaded.repairs.len() {
                    true => opened.select_repair(first + row),
                    false => Ok(()),
                }
            }
            Zone::Mode(_) | Zone::Side(_) | Zone::Changes => Ok(()),
        }
    }

    /// The height of a zone.
    fn area_of(&self, zone: Zone) -> usize {
        let mut zones = self.zones.iter();
        let found = zones.find(|(_, other)| *other == zone);
        found.map_or(0, |(area, _)| area.height.into())
    }

    fn wheel(&mut self, zone: Zone, by: isize) -> Result<(), CoreError> {
        match (zone, &mut self.opened) {
            (Zone::Changes, _) => {
                let to = self.diff.selected.saturating_add_signed(by);
                self.diff.select(to)?;
            }
            (Zone::Side(pane), _) => {
                let side = match pane {
                    Pane::Original => &mut self.diff.original,
                    _ => &mut self.diff.modified,
                };
                if let Some(side) = side {
                    side.outline.move_rows(by);
                }
            }
            (Zone::Graph, Some(opened)) => opened.canvas.pan(0, by as i32),
            (Zone::Tree, Some(opened)) => opened.tree.move_rows(by),
            (Zone::Text | Zone::Source, Some(opened)) if self.mode == Mode::Format => {
                opened.repair = None;
                opened.text.move_rows(by);
            }
            (Zone::Text, Some(opened)) => {
                opened.text.move_rows(by);
                opened.canvas.follow = true;
                opened.tree.go_to(opened.text.cursor)?;
            }
            (Zone::Repairs, Some(opened)) => {
                let to = opened.repair.unwrap_or(0).saturating_add_signed(by);
                opened.select_repair(to)?;
            }
            _ => {}
        }
        Ok(())
    }
}

/// The first of a list's rows on view, when the selected one is kept there.
pub fn first_on_view(selected: usize, height: usize) -> usize {
    (selected + 1).saturating_sub(height.max(1))
}

/// Select a clicked row, or fold it if it is selected already.
fn pick(outline: &mut Outline, row: usize) -> Result<(), CoreError> {
    let before = outline.cursor;
    let row = outline.view.top + row;
    if row < outline.folds.visible_count() {
        outline.select_row(row);
        if outline.cursor == before {
            return outline.toggle();
        }
    }
    Ok(())
}

fn keep(loaded: &Loaded, most: usize) -> Kept {
    let text = loaded.source.to_utf8_lossy();
    Kept::new(&loaded.name, &text, loaded.records.is_some(), most)
}

fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    let first = characters.next().map(|first| first.to_uppercase());
    first.into_iter().flatten().chain(characters).collect()
}

/// Keys that move in a document and fold it. Returns whether it was one.
fn outline_key(outline: &mut Outline, key: KeyEvent) -> Result<bool, CoreError> {
    let page = outline.view.height.max(1) as isize;
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('d') => outline.move_rows((page / 2).max(1)),
            KeyCode::Char('u') => outline.move_rows(-(page / 2).max(1)),
            KeyCode::Char('f') => outline.move_rows(page),
            KeyCode::Char('b') => outline.move_rows(-page),
            _ => return Ok(false),
        }
        return Ok(true);
    }
    match key.code {
        KeyCode::Right if shift => outline.scroll_right(),
        KeyCode::Left if shift => outline.scroll_left(),
        KeyCode::Char('>') => outline.scroll_right(),
        KeyCode::Char('<') => outline.scroll_left(),
        KeyCode::Char('0') => outline.view.left = 0,
        KeyCode::Down | KeyCode::Char('j') => outline.move_rows(1),
        KeyCode::Up | KeyCode::Char('k') => outline.move_rows(-1),
        KeyCode::PageDown => outline.move_rows(page),
        KeyCode::PageUp => outline.move_rows(-page),
        KeyCode::Home | KeyCode::Char('g') => outline.move_rows(isize::MIN),
        KeyCode::End | KeyCode::Char('G') => outline.move_rows(isize::MAX),
        KeyCode::Right | KeyCode::Char('l') => outline.enter()?,
        KeyCode::Left | KeyCode::Char('h') => outline.leave()?,
        _ => return fold_key(outline, key.code),
    }
    Ok(true)
}

fn fold_key(outline: &mut Outline, code: KeyCode) -> Result<bool, CoreError> {
    match code {
        KeyCode::Enter | KeyCode::Char(' ') => outline.toggle()?,
        // The first level stays open, or there would be nothing left to look at.
        KeyCode::Char('C') => outline.open_to(1)?,
        KeyCode::Char('E') => outline.open_all()?,
        KeyCode::Char('+' | '=') => drop(outline.open_level(true)?),
        KeyCode::Char('-') => drop(outline.open_level(false)?),
        _ => return Ok(false),
    }
    Ok(true)
}

fn graph_key(opened: &mut Opened, key: KeyEvent) -> Result<bool, CoreError> {
    let (canvas, outline) = (&mut opened.canvas, &mut opened.tree);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return Ok(false);
    }
    match key.code {
        KeyCode::Down if shift => canvas.pan(0, 4),
        KeyCode::Up if shift => canvas.pan(0, -4),
        KeyCode::Char('>') => canvas.pan(8, 0),
        KeyCode::Char('<') => canvas.pan(-8, 0),
        KeyCode::Right if shift => canvas.pan(8, 0),
        KeyCode::Left if shift => canvas.pan(-8, 0),
        KeyCode::Down | KeyCode::Char('j') => canvas.move_rows(outline, 1),
        KeyCode::Up | KeyCode::Char('k') => canvas.move_rows(outline, -1),
        KeyCode::PageDown => canvas.move_rows(outline, 10),
        KeyCode::PageUp => canvas.move_rows(outline, -10),
        KeyCode::Right | KeyCode::Char('l') => canvas.enter(outline)?,
        KeyCode::Left | KeyCode::Char('h') => canvas.leave(outline)?,
        KeyCode::Home | KeyCode::Char('g' | '0') => {
            outline.cursor = 0;
            canvas.follow = true;
        }
        code => {
            canvas.follow = true;
            return fold_key(outline, code);
        }
    }
    Ok(true)
}

/// The files to start with.
pub fn start(app: &mut App, files: &[PathBuf]) -> Result<(), String> {
    let how = app.settings.how;
    let open = |file: &PathBuf| match file.as_os_str() == "-" {
        true => document::open(None, how),
        false => document::open(Some(file), how),
    };
    match files {
        [] => {}
        [file] => app.show(open(file)?, Target::Document, true),
        [original, modified, ..] => {
            let (original, modified) = (open(original)?, open(modified)?);
            app.show(original, Target::Original, true);
            app.show(modified, Target::Modified, true);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::fs;

    const ORDER: &str =
        r#"{"order": {"id": 7, "items": [{"sku": "a"}, {"sku": "b"}]}, "ok": true}"#;

    fn app(text: &str) -> App {
        let mut app = App::new(Settings::default(), History::default());
        app.paste(text);
        app
    }

    /// Press keys, one for each character. Draw after each, as the main loop does.
    fn press(app: &mut App, keys: &str) -> String {
        let mut screen = draw(app, 120, 30);
        for key in keys.chars() {
            let code = match key {
                '⏎' => KeyCode::Enter,
                '⎋' => KeyCode::Esc,
                '⇥' => KeyCode::Tab,
                '↓' => KeyCode::Down,
                key => KeyCode::Char(key),
            };
            app.key(KeyEvent::from(code));
            screen = draw(app, 120, 30);
        }
        screen
    }

    fn draw(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(app, frame)).unwrap();
        terminal.backend().to_string()
    }

    fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
        let modifiers = KeyModifiers::NONE;
        app.mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers,
        });
        draw(app, 120, 30);
    }

    fn copied(app: &mut App, keys: &str) -> String {
        press(app, keys);
        match app.effects().pop() {
            Some(Effect::Copy(text, _)) => text,
            other => panic!("copied nothing: {other:?}"),
        }
    }

    #[test]
    fn views_share_the_selected_node() {
        let mut app = app(ORDER);
        press(&mut app, "/sku⏎n2");
        assert_eq!(copied(&mut app, "yp"), "$.order.items[1].sku");
        // The tree has no lines for closing brackets, so moving there differs.
        assert_eq!(copied(&mut app, "kkkyp"), "$.order.items[0]");
        assert_eq!(copied(&mut app, "tlyp"), "$.order.items[0].sku");
        assert_eq!(copied(&mut app, "1yv"), "\"a\"");
        assert_eq!(copied(&mut app, "ys"), "\"sku\": \"a\"");
        let minified: String = ORDER.split(' ').collect();
        assert_eq!(copied(&mut app, "ym"), minified);
    }

    #[test]
    fn a_match_in_a_value_lights_the_value() {
        let mut app = app(r#"{"name": "x", "x": 1}"#);
        press(&mut app, "/x⏎");
        let opened = app.opened.as_ref().unwrap();
        let search = opened.search.as_ref().unwrap();
        let on = |line| search.styles(&opened.loaded.formatted, line);
        let [other, current] = [false, true].map(|it| Some(crate::theme::found(it)));
        assert_eq!(on(1), [None, current]);
        assert_eq!(on(2), [other, None]);
        assert_eq!(on(0), [None, None]);
    }

    #[test]
    fn search_follows_typing_and_goes_back_when_cancelled() {
        let mut app = app(ORDER);
        press(&mut app, "j/ok");
        assert_eq!(app.opened.as_ref().unwrap().text.path(), "$.ok");
        press(&mut app, "⎋");
        assert_eq!(app.opened.as_ref().unwrap().text.path(), "$.order");
        assert!(press(&mut app, "/nope").contains("Nothing found"));
        assert!(press(&mut app, "⏎").contains("Nothing found for nope"));
        // Only names, then only values.
        assert!(press(&mut app, "/true⇥").contains("Nothing found"));
        assert!(press(&mut app, "⇥⏎").contains("match 1/1"));
    }

    #[test]
    fn repairs_are_shown_in_the_text_and_in_the_source() {
        let mut app = app("{name: 'Ada',\n age: 36,}");
        let screen = press(&mut app, "sr↓↓");
        assert!(screen.contains("repair 3/"), "{screen}");
        assert_eq!(app.opened.as_ref().unwrap().text.path(), "$.age");
        assert!(!press(&mut app, "⏎").contains("repair 3/"));
        let screen = press(&mut app, "s1");
        assert!(screen.contains("3 repairs"), "{screen}");
    }

    #[test]
    fn a_comparison_is_applied_and_saved() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        fs::write(path("a.json"), r#"{"v": 1, "old": 0}"#).unwrap();
        fs::write(path("b.json"), r#"{"v": 2, "new": [1]}"#).unwrap();
        let mut app = App::new(Settings::default(), History::default());
        start(&mut app, &[path("a.json"), path("b.json")]).unwrap();
        assert!(press(&mut app, "").contains("change 1/3"));
        press(&mut app, "A");
        // Quitting, opening another original and clearing would lose the changes.
        assert!(press(&mut app, "q").contains("not saved"));
        assert_eq!(app.effects(), []);
        press(&mut app, "w⏎");
        let merged = fs::read_to_string(path("a.merged.json")).unwrap();
        assert_eq!(merged, "{\n  \"v\": 2,\n  \"new\": [\n    1\n  ]\n}\n");
        press(&mut app, "q");
        assert_eq!(app.effects(), [Effect::Quit]);
        press(&mut app, "Uq");
        assert!(!app.diff.unsaved);
        assert_eq!(app.history.lists.comparisons.len(), 1);
        assert_eq!(app.history.lists.files.len(), 2);
    }

    #[test]
    fn long_numbers_keep_their_digits() {
        // A double holds none of these, and takes the two ids for the same number.
        let (old, new) = ("9007199254740993", "9007199254740992");
        let text = format!(r#"{{"id": {old}, "big": 1e400, "pi": 3.141592653589793238}}"#);
        let mut app = app(&text);
        let screen = press(&mut app, &format!("/{old}⏎"));
        assert!(screen.contains("match 1/1"), "{screen}");
        assert!(app.opened.as_ref().unwrap().loaded.repairs.is_empty());
        assert_eq!(copied(&mut app, "yv"), old);
        assert_eq!(copied(&mut app, "ym"), text.replace(' ', ""));
        for view in ["2", "t"] {
            assert!(press(&mut app, view).contains(old));
        }

        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        let records = |to| format!("{{\"to\":{to}}}\n{{\"to\":-12345678901234567890}}\n");
        fs::write(path("a.ndjson"), records(new)).unwrap();
        fs::write(path("b.ndjson"), records(old)).unwrap();
        let mut app = App::new(Settings::default(), History::default());
        start(&mut app, &[path("a.ndjson"), path("b.ndjson")]).unwrap();
        let screen = press(&mut app, "");
        assert!(screen.contains("change 1/1"), "{screen}");
        assert!(screen.contains("…0992 → …0993"), "{screen}");
        press(&mut app, "Aw⏎");
        let merged = fs::read_to_string(path("a.merged.ndjson")).unwrap();
        assert_eq!(merged, records(old));
    }

    #[test]
    fn a_document_is_compared_with_a_pasted_one() {
        let mut app = app(ORDER);
        press(&mut app, "d⎋");
        app.paste(&ORDER.replace("true", "false"));
        assert!(press(&mut app, "").contains("$.ok"));
        assert_eq!(copied(&mut app, "yp"), "$.ok");
        // The document is still there.
        assert!(press(&mut app, "1").contains("\"ok\": true"));
    }

    #[test]
    fn records_are_saved_as_lines_or_as_an_array() {
        let folder = tempfile::tempdir().unwrap();
        let records = "{\"a\": 1}\n{\"a\": [2, {}]}\n3\n";
        let mut app = App::new(Settings::default(), History::default());
        for (name, saved) in [
            ("some.ndjson", "{\"a\":1}\n{\"a\":[2,{}]}\n3\n"),
            ("some.json", "[\n  {\n    \"a\": 1\n  },"),
        ] {
            app.open_text("records", records, true, Target::Document, true);
            press(&mut app, "w");
            let path = folder.path().join(name);
            let Some(Overlay::Save(dialog)) = &mut app.overlay else {
                panic!("no dialog");
            };
            assert_eq!(dialog.field.text, "untitled.formatted.ndjson");
            dialog.field.set(path.to_str().unwrap().into());
            press(&mut app, "⏎");
            assert!(fs::read_to_string(path).unwrap().starts_with(saved));
        }
    }

    #[test]
    fn edited_text_replaces_the_document() {
        let mut app = app("{a: 1}");
        press(&mut app, "e");
        assert_eq!(
            app.effects(),
            [Effect::Edit("{a: 1}".into(), Target::Document)]
        );
        app.edited("{a: 2}", Target::Document);
        assert!(press(&mut app, "").contains("pasted (edited)"));
        app.edited("{a: 3}", Target::Document);
        assert!(!press(&mut app, "").contains("(edited) (edited)"));
        assert_eq!(copied(&mut app, "ym"), r#"{"a":3}"#);
    }

    #[test]
    fn history_opens_names_and_removes() {
        let mut app = app("[1]");
        app.paste("[2]\r\n");
        press(&mut app, "Hj⏎");
        assert_eq!(copied(&mut app, "ym"), "[1]");
        // Looking at something again does not add it again.
        assert_eq!(app.history.lists.documents.len(), 2);
        assert!(press(&mut app, "Hrmine⏎").contains("mine"));
        press(&mut app, "x");
        assert_eq!(app.history.lists.documents.len(), 1);
        press(&mut app, "Xj");
        assert_eq!(app.history.lists.documents.len(), 1);
        press(&mut app, "XX");
        assert_eq!(app.history.lists.documents.len(), 0);
    }

    #[test]
    fn the_mouse_selects_folds_and_changes_views() {
        let mut app = app(ORDER);
        press(&mut app, "");
        let click = MouseEventKind::Down(MouseButton::Left);
        mouse(&mut app, click, 20, 5);
        assert_eq!(app.opened.as_ref().unwrap().text.path(), "$.order.items");
        mouse(&mut app, click, 20, 5);
        assert!(press(&mut app, "").contains("[ 2 items ]"));
        mouse(&mut app, MouseEventKind::ScrollDown, 20, 5);
        assert_eq!(app.opened.as_ref().unwrap().text.path(), "$");
        mouse(&mut app, click, 25, 0);
        assert!(app.mode == Mode::Visual);
        mouse(&mut app, click, 5, 3);
        assert_eq!(app.opened.as_ref().unwrap().tree.path(), "$.order");
        mouse(&mut app, click, 40, 0);
        assert!(app.mode == Mode::Diff);
    }

    #[test]
    fn everything_is_drawn_in_the_colors_of_the_theme() {
        let every = crate::theme::choose_distinct();
        let mut seen = std::collections::HashSet::new();
        let mut look = |app: &mut App, keys: &str| {
            for key in std::iter::once("").chain(keys.split_inclusive(|_| true)) {
                press(app, key);
                let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
                terminal.draw(|frame| ui::draw(app, frame)).unwrap();
                for cell in &terminal.backend().buffer().content {
                    seen.extend([cell.fg, cell.bg]);
                }
            }
        };
        look(&mut app(""), "123?");
        let text = "{name: 'a', \"b\": [1, null, {\"a\": tru}], \"c\": \"a\"";
        look(&mut app(text), "?⎋sr↓↓⎋/a⏎n2tjl?⎋y⎋w⎋H⎋o⎋/zzz⏎");
        let mut comparing = app(ORDER);
        press(&mut comparing, "d⎋");
        comparing.paste(r#"{"order": {"id": 8, "new": 1}, "more": 2}"#);
        look(&mut comparing, "axSS⇥⇥⇥wqq");
        for color in &seen {
            assert!(every.contains(color), "{color} is not of the theme");
        }
        for color in &every {
            assert!(seen.contains(color), "{color} is never used");
        }
    }

    #[test]
    fn settings_are_what_is_shown_first() {
        let settings = Settings {
            graph: true,
            line_numbers: false,
            show_source: true,
            ..Settings::default()
        };
        let mut app = App::new(settings, History::default());
        app.paste("{a: 1}");
        let screen = press(&mut app, "");
        assert!(screen.contains(" Source "), "{screen}");
        assert!(!screen.contains(" 2     \"a\""), "{screen}");
        // The graph is laid out and on view without pressing t.
        let screen = press(&mut app, "2");
        assert!(
            screen.contains("╮") && screen.contains("line 1"),
            "{screen}"
        );
        assert_eq!(app.opened.as_ref().unwrap().canvas.drawn().0, 2);
        assert!(app.graph);
    }

    #[test]
    fn one_pane_can_take_all_the_room_and_borders_can_be_moved() {
        let mut app = app(ORDER);
        assert!(press(&mut app, "s").contains(" Source "), "beside the text");
        assert!(!press(&mut app, "z").contains(" Source "));
        // Asking for the source shows it, rather than hiding what is not on view.
        assert!(press(&mut app, "s").contains(" Source "));
        let width = |app: &App| {
            let source = app.zones.iter().find(|(_, zone)| *zone == Zone::Source);
            source.unwrap().0.width
        };
        let before = width(&app);
        press(&mut app, "]]");
        assert_eq!(width(&app), before + 12);
        press(&mut app, &"[".repeat(30));
        assert_eq!(width(&app), 22);

        press(&mut app, "d⎋");
        app.paste("{}");
        let screen = press(&mut app, "z");
        assert!(screen.contains("Changes") && !screen.contains("Original"));
        let screen = press(&mut app, "⇥");
        assert!(screen.contains("Modified") && !screen.contains("Changes"));
    }

    #[test]
    fn one_side_of_a_comparison_can_be_cleared() {
        let clear = |app: &mut App| {
            app.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
            draw(app, 120, 30)
        };
        let mut app = app(r#"{"a": 1}"#);
        press(&mut app, "d⎋");
        app.paste(r#"{"a": 2}"#);
        press(&mut app, "a⇥");
        assert_eq!(app.diff.pane, Pane::Modified);
        // What was applied is still there, so nothing is lost and nothing is asked.
        clear(&mut app);
        assert!(app.diff.modified.is_none() && app.diff.unsaved);
        app.paste(r#"{"a": 2}"#);
        assert!(press(&mut app, "").contains("No differences"));
        press(&mut app, "⇥⇥");
        assert_eq!(app.diff.pane, Pane::Original);
        assert!(clear(&mut app).contains("not saved"));
        assert!(app.diff.original.is_some());
        clear(&mut app);
        assert!(app.diff.original.is_none() && app.diff.modified.is_some());
    }

    #[test]
    fn the_status_says_how_the_document_is() {
        let mut fine = app("{\"a\": [1, 2]}");
        let screen = press(&mut fine, "");
        assert!(screen.contains("Valid JSON") && screen.contains("13 B"));
        assert!(press(&mut fine, "2").contains("4 nodes"));
        assert!(press(&mut app("{a: 1}"), "").contains("Repaired"));
        // No repair is listed for this one, but it was not valid either.
        let mut comma = app("{\"a\": 1,}");
        assert!(press(&mut comma, "").contains("Repaired"));
        assert!(press(&mut comma, "r").contains("trailing comma before 1:9"));
        assert!(!press(&mut app(""), "").contains("JSON ·"));
    }

    #[test]
    fn all_of_the_help_can_be_reached() {
        for (width, height) in [(120, 40), (100, 24), (80, 24), (50, 12)] {
            for mode in ["1", "2", "3"] {
                let mut app = app(ORDER);
                press(&mut app, mode);
                press(&mut app, "?");
                let mut seen = draw(&mut app, width, height);
                assert!(seen.contains("this view"), "{seen}");
                for _ in 0..80 {
                    app.key(KeyEvent::from(KeyCode::Down));
                    seen += &draw(&mut app, width, height);
                }
                for text in [
                    "Apply, reject",
                    "Tree or graph",
                    "Next and prev",
                    "This help",
                ] {
                    assert!(seen.contains(text), "{text} at {width}x{height}");
                }
                // Scrolling stops at the end, so one key up is seen.
                let last = draw(&mut app, width, height);
                app.key(KeyEvent::from(KeyCode::Up));
                let is_whole = draw(&mut app, width, height) == last;
                assert_eq!(is_whole, (width, height) == (120, 40), "{last}");
                app.key(KeyEvent::from(KeyCode::Esc));
                assert!(app.overlay.is_none());
            }
        }
    }

    #[test]
    fn icons_change_nothing_but_how_it_looks() {
        use crate::icons::{Icons, choose};
        for icons in [Icons::Nerd, Icons::None, Icons::Unicode] {
            choose(icons);
            let mut app = app("{\"a\": [1, null], b: 2}");
            let screen = press(&mut app, "");
            let has_nerd = screen.contains('\u{eb0f}');
            assert_eq!(has_nerd, icons == Icons::Nerd, "{screen}");
            assert_eq!(copied(&mut app, "2jyp"), "$.a");
            // Tabs are clicked where they are drawn.
            let tab = app
                .zones
                .iter()
                .find(|(_, zone)| *zone == Zone::Mode(Mode::Diff));
            let (area, _) = *tab.unwrap();
            mouse(&mut app, MouseEventKind::Down(MouseButton::Left), area.x, 0);
            assert_eq!(app.mode, Mode::Diff);
        }
    }

    /// Every key in every view, with and without documents, in odd sizes.
    #[test]
    fn no_key_breaks_any_view() {
        let keys: Vec<KeyCode> = (' '..='~')
            .map(KeyCode::Char)
            .chain([
                KeyCode::Enter,
                KeyCode::Esc,
                KeyCode::Tab,
                KeyCode::Up,
                KeyCode::Down,
                KeyCode::Left,
                KeyCode::Right,
                KeyCode::PageDown,
                KeyCode::PageUp,
                KeyCode::End,
                KeyCode::Home,
                KeyCode::Backspace,
            ])
            .collect();
        let texts = ["", "1", "[]", "{a: '日本\t', b: [[{}]], c: ", ORDER];
        let mut seed = 7_u64;
        for (width, height) in [(120, 30), (70, 12), (9, 5), (1, 1)] {
            for text in texts {
                let mut app = App::new(Settings::default(), History::default());
                if !text.is_empty() {
                    app.paste(text);
                }
                for step in 0..1500 {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let key = keys[(seed >> 33) as usize % keys.len()];
                    // Files are left alone here.
                    if matches!(&app.overlay, Some(Overlay::Save(_) | Overlay::Open(..))) {
                        app.overlay = None;
                    }
                    app.key(KeyEvent::from(key));
                    if step % 200 == 199 {
                        app.paste(ORDER);
                    }
                    if step % 3 == 0 {
                        draw(&mut app, width, height);
                    }
                }
            }
        }
    }
}
