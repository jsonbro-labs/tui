//! A document as rows that fold, with a cursor. Text, tree, graph and comparison share it.

use crate::text::{columns, printable};
use crate::theme;
use jsonbro_core::{
    ClosingLines, CoreError, Folds, FormattedDocument, JsString, LineKind, LineTokenKind,
    SearchMatch, SearchOptions, format_path,
};
use ratatui::style::Style;
use std::ops::Range;
use std::rc::Rc;

/// Columns to move sideways at a time.
const SIDE_STEP: usize = 8;

/// The part of a document that fits on the screen. Drawing measures it.
#[derive(Default)]
pub struct Viewport {
    /// First row.
    pub top: usize,
    /// First column.
    pub left: usize,
    pub height: usize,
    pub width: usize,
    /// Whether a line on view goes on to the right.
    pub more_right: bool,
}

pub struct Outline {
    pub document: Rc<FormattedDocument>,
    pub folds: Folds,
    closers: ClosingLines,
    /// The selected formatted line. Always on a visible row.
    pub cursor: usize,
    pub view: Viewport,
}

impl Outline {
    pub fn new(document: Rc<FormattedDocument>, closers: ClosingLines) -> Result<Self, CoreError> {
        Ok(Self {
            folds: Folds::new(&document, closers)?,
            document,
            closers,
            cursor: 0,
            view: Viewport::default(),
        })
    }

    /// The row of the selected line.
    pub fn row(&self) -> usize {
        self.folds.row_at(self.cursor).unwrap_or(0)
    }

    /// Move over visible rows, stopping at either end.
    pub fn move_rows(&mut self, by: isize) {
        self.select_row(self.row().saturating_add_signed(by));
    }

    /// Select a row, or the last one.
    pub fn select_row(&mut self, row: usize) {
        let last = self.folds.visible_count().saturating_sub(1);
        self.cursor = self.folds.line_at(row.min(last)).unwrap_or(0);
    }

    /// Have the cursor on view, moving as little as needed, and leave no gap at the end.
    pub fn follow(&mut self, height: usize, width: usize) {
        self.view.height = height;
        self.view.width = width;
        self.view.top = self
            .view
            .top
            .min(self.row())
            .max((self.row() + 1).saturating_sub(height))
            .min(self.folds.visible_count().saturating_sub(height));
    }

    pub fn scroll_right(&mut self) {
        if self.view.more_right {
            self.view.left += SIDE_STEP;
        }
    }

    pub fn scroll_left(&mut self) {
        self.view.left = self.view.left.saturating_sub(SIDE_STEP);
    }

    /// The node a line belongs to: itself, or for a closing bracket what it closes.
    pub fn node_line(&self, line: usize) -> Result<usize, CoreError> {
        let entry = self.document.line(line)?;
        Ok(match entry.kind {
            LineKind::Closer => entry.parent.unwrap_or(line),
            _ => line,
        })
    }

    /// The selected node.
    pub fn node(&self) -> Result<usize, CoreError> {
        self.node_line(self.cursor)
    }

    /// The container a line opens or closes, if it can fold.
    fn foldable(&self, line: usize) -> Result<Option<usize>, CoreError> {
        let node = self.node_line(line)?;
        Ok(self.document.line(node)?.fold_end.map(|_| node))
    }

    pub fn toggle(&mut self) -> Result<(), CoreError> {
        if let Some(container) = self.foldable(self.cursor)? {
            self.folds.toggle(container)?;
            self.cursor = container;
        }
        Ok(())
    }

    /// Open a container, or step into one that is open.
    pub fn enter(&mut self) -> Result<(), CoreError> {
        if self.foldable(self.cursor)? == Some(self.cursor) {
            if self.folds.is_collapsed(self.cursor) {
                self.folds.toggle(self.cursor)?;
            } else {
                self.cursor += 1;
            }
        }
        Ok(())
    }

    /// Close a container, or step out to the one around.
    pub fn leave(&mut self) -> Result<(), CoreError> {
        match self.foldable(self.cursor)? {
            Some(container) if !self.folds.is_collapsed(container) => self.toggle(),
            _ => self.step_out(),
        }
    }

    /// Select the container around.
    pub fn step_out(&mut self) -> Result<(), CoreError> {
        if let Some(parent) = self.document.line(self.cursor)?.parent {
            self.cursor = parent;
        }
        Ok(())
    }

    /// Fold everything `depth` levels down, and open what is above.
    pub fn open_to(&mut self, depth: usize) -> Result<(), CoreError> {
        self.folds.collapse_below_depth(depth)?;
        self.show_cursor()
    }

    pub fn open_all(&mut self) -> Result<(), CoreError> {
        self.folds.expand_all()
    }

    /// Open one level more, or one less, than the deepest container on view.
    ///
    /// The first level always stays open, or there would be nothing left to look at.
    pub fn open_level(&mut self, deeper: bool) -> Result<usize, CoreError> {
        let mut depth = 0;
        for line in 0..self.document.line_count() {
            let entry = self.document.line(line)?;
            if entry.fold_end.is_some()
                && !self.folds.is_collapsed(line)
                && self.folds.row_at(line).is_some()
            {
                depth = depth.max(entry.depth + 1);
            }
        }
        let depth = if deeper { depth + 1 } else { depth.max(2) - 1 };
        self.open_to(depth)?;
        Ok(depth)
    }

    /// After folding, move out to the nearest container still on view.
    fn show_cursor(&mut self) -> Result<(), CoreError> {
        while self.folds.row_at(self.cursor).is_none() {
            self.cursor = self.document.line(self.cursor)?.parent.unwrap_or(0);
        }
        Ok(())
    }

    /// Go to a line, opening whatever hides it.
    pub fn go_to(&mut self, line: usize) -> Result<(), CoreError> {
        let line = match self.closers {
            ClosingLines::Show => line,
            ClosingLines::Hide => self.node_line(line)?,
        };
        self.folds.expose(line)?;
        if self.folds.row_at(line).is_none() {
            // `expose` cannot reach roots after the first one.
            self.folds.expand_all()?;
        }
        self.cursor = line;
        Ok(())
    }

    /// Go to a match, scrolling sideways if it is far along its line.
    pub fn go_to_match(&mut self, found: &SearchMatch) -> Result<(), CoreError> {
        let text = self.document.line_text(found.line)?;
        let start = columns(&text[..found.range.start.min(text.len())]);
        let end = start + found.range.len();
        if end <= self.view.width {
            self.view.left = 0;
        } else if start < self.view.left || end > self.view.left + self.view.width {
            self.view.left = start.saturating_sub(self.view.width / 2);
        }
        self.go_to(found.line)
    }

    /// Where the selected node is, such as `$.users[0].name`.
    pub fn path(&self) -> String {
        self.node()
            .and_then(|line| self.document.path_for_line(line))
            .map(|path| printable(&format_path(&path).to_utf8_lossy()))
            .unwrap_or_default()
    }

    /// The lines a node covers.
    pub fn lines_of(&self, line: usize) -> Result<Range<usize>, CoreError> {
        Ok(line..self.document.line(line)?.fold_end.unwrap_or(line) + 1)
    }
}

/// The text of some whole lines without optional whitespace.
///
/// Formatted text holds nothing else between its tokens, so joining them is enough.
pub fn compact(document: &FormattedDocument, lines: Range<usize>) -> Result<Vec<u16>, CoreError> {
    let mut out = Vec::new();
    for line in lines {
        let text = document.line_text(line)?;
        for token in document.line_tokens(line)? {
            out.extend_from_slice(&text[token.range]);
        }
    }
    if out.last() == Some(&u16::from(b',')) {
        out.pop();
    }
    Ok(out)
}

/// A search that found something.
pub struct Search {
    /// In document order, and never empty.
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
    pub current: usize,
}
impl Search {
    /// Search a document, starting at a line. Finds nothing for an empty term.
    pub fn run(
        document: &FormattedDocument,
        term: &str,
        options: &SearchOptions,
        from: usize,
    ) -> Result<Option<Self>, CoreError> {
        let result = document.search(&JsString::from(term), options)?;
        // Go back to the top when nothing follows.
        let next = result.matches.partition_point(|found| found.line < from);
        let current = if next < result.matches.len() { next } else { 0 };
        Ok((!result.matches.is_empty()).then_some(Self {
            matches: result.matches,
            truncated: result.truncated,
            current,
        }))
    }

    pub fn step(&mut self, forward: bool) {
        let count = self.matches.len();
        let step = if forward { 1 } else { count - 1 };
        self.current = (self.current + step) % count;
    }

    /// The matches on a line, and which of them is the current one.
    pub fn on(&self, line: usize) -> (&[SearchMatch], Option<usize>) {
        let start = self.matches.partition_point(|found| found.line < line);
        let count = self.matches[start..].partition_point(|found| found.line == line);
        let current = self.current.checked_sub(start).filter(|&at| at < count);
        (&self.matches[start..start + count], current)
    }

    /// How to light the name and the value of a node, for each that has a match.
    pub fn styles(&self, document: &FormattedDocument, line: usize) -> [Option<Style>; 2] {
        let (matches, current) = self.on(line);
        let mut styles = [None; 2];
        if matches.is_empty() {
            return styles;
        }
        let first = document.line_tokens(line).ok().and_then(|mut it| it.next());
        let name = first.filter(|token| token.kind == LineTokenKind::Key);
        let name_end = name.map_or(0, |token| token.range.end);
        for (at, found) in matches.iter().enumerate() {
            let is_current = current == Some(at);
            let style = &mut styles[usize::from(found.range.start >= name_end)];
            if style.is_none() || is_current {
                *style = Some(theme::found(is_current));
            }
        }
        styles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Loaded;

    // 0 {  1 "a": [  2 1,  3 2  4 ],  5 "b": {  6 "c": 3  7 }  8 }
    const NESTED: &str = r#"{"a": [1, 2], "b": {"c": 3}}"#;

    fn outline(text: &str, closers: ClosingLines) -> Outline {
        let loaded = Loaded::from_bytes("test", text.as_bytes(), Default::default()).unwrap();
        Outline::new(loaded.formatted, closers).unwrap()
    }
    fn text(text: &str) -> Outline {
        outline(text, ClosingLines::Show)
    }

    #[test]
    fn moving_skips_folded_lines_and_stops_at_the_ends() {
        let mut outline = text(NESTED);
        outline.move_rows(1);
        outline.toggle().unwrap();
        assert_eq!((outline.cursor, outline.folds.visible_count()), (1, 6));
        outline.move_rows(1);
        assert_eq!(outline.cursor, 5);
        outline.move_rows(isize::MAX);
        assert_eq!(outline.cursor, 8);
        outline.move_rows(isize::MIN);
        assert_eq!(outline.cursor, 0);
    }

    #[test]
    fn left_closes_then_steps_out_and_right_opens_then_steps_in() {
        let mut outline = text(NESTED);
        outline.cursor = 2;
        outline.leave().unwrap();
        assert_eq!(outline.cursor, 1);
        outline.leave().unwrap();
        assert!(outline.folds.is_collapsed(1));
        outline.leave().unwrap();
        assert_eq!(outline.cursor, 0);
        outline.cursor = 1;
        outline.enter().unwrap();
        assert!(!outline.folds.is_collapsed(1));
        outline.enter().unwrap();
        assert_eq!(outline.cursor, 2);
    }

    #[test]
    fn folding_from_a_closing_bracket_selects_its_container() {
        let mut outline = text(NESTED);
        outline.cursor = 4;
        outline.toggle().unwrap();
        assert_eq!(outline.cursor, 1);
        assert!(outline.folds.is_collapsed(1));
    }

    #[test]
    fn folding_everything_moves_the_cursor_to_what_is_left() {
        let mut outline = text(NESTED);
        outline.cursor = 6;
        outline.open_to(1).unwrap();
        assert_eq!((outline.cursor, outline.folds.visible_count()), (5, 4));
        outline.open_all().unwrap();
        assert_eq!((outline.cursor, outline.folds.visible_count()), (5, 9));
    }

    #[test]
    fn levels_open_and_close_one_at_a_time() {
        let mut outline = text(r#"{"a": {"b": {"c": 1}}}"#);
        assert_eq!(outline.open_level(false).unwrap(), 2);
        assert_eq!(outline.open_level(false).unwrap(), 1);
        assert_eq!(outline.open_level(false).unwrap(), 1);
        assert_eq!(outline.open_level(true).unwrap(), 2);
        assert!(outline.folds.is_collapsed(2));
        assert!(!outline.folds.is_collapsed(1));
    }

    #[test]
    fn a_tree_never_selects_a_closing_bracket() {
        let mut outline = outline(NESTED, ClosingLines::Hide);
        outline.go_to(4).unwrap();
        assert_eq!(outline.cursor, 1);
        outline.move_rows(isize::MAX);
        assert_eq!(outline.cursor, 6);
    }

    #[test]
    fn every_line_of_a_second_root_can_be_reached() {
        let mut outline = text(r#"{"a": 1}, {"b": {"c": 2}}"#);
        outline.open_to(1).unwrap();
        for line in 0..outline.document.line_count() {
            outline.go_to(line).unwrap();
            assert!(outline.folds.row_at(outline.cursor).is_some());
            outline.leave().unwrap();
            outline.leave().unwrap();
            assert!(outline.folds.row_at(outline.cursor).is_some());
        }
    }

    #[test]
    fn compact_text_is_what_the_core_would_write() {
        let source = r#"{"a, b": [1, -2.5e30, {}, []], "c": "x: \" [", "d": {"e": null}}"#;
        let document = text(source).document;
        let all = compact(&document, 0..document.line_count()).unwrap();
        let parsed = jsonbro_core::parse(source, &Default::default()).unwrap();
        let expected = jsonbro_core::minify(&parsed, 1000).unwrap();
        assert_eq!(all, expected.units());
        // Line 1 is `"a, b": [`, up to its bracket on line 6.
        let one = compact(&document, 1..7).unwrap();
        assert_eq!(
            String::from_utf16(&one).unwrap(),
            r#""a, b":[1,-2.5e+30,{},[]]"#
        );
    }

    #[test]
    fn a_search_starts_at_the_cursor_and_wraps() {
        let document = text(r#"{"x": 1, "in": {"x": 2}, "y": "x"}"#).document;
        let mut search = Search::run(&document, "x", &SearchOptions::default(), 2)
            .unwrap()
            .unwrap();
        let line = |search: &Search| search.matches[search.current].line;
        assert_eq!(line(&search), 3);
        search.step(true);
        search.step(true);
        assert_eq!(line(&search), 1);
        search.step(false);
        assert_eq!(line(&search), 5);
    }
}
