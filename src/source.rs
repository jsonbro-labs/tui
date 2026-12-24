//! The text a document was read from, wrapped to the width there is.

use crate::text::{decode, shown};
use crate::theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

#[derive(Default)]
pub struct SourceView {
    /// Start of each row and its line number.
    rows: Vec<(u32, u32)>,
    /// The width they were made for.
    width: usize,
    pub top: usize,
}

impl SourceView {
    fn wrap(&mut self, text: &[u16], width: usize) {
        if self.width == width && !self.rows.is_empty() {
            return;
        }
        self.width = width;
        self.rows = vec![(0, 1)];
        let (mut at, mut column, mut line) = (0, 0, 1);
        for character in decode(text) {
            let glyph_width = shown(character).1;
            if character != '\n' && column + glyph_width > width.max(2) {
                self.rows.push((at, line));
                column = 0;
            }
            at += character.len_utf16() as u32;
            column += glyph_width;
            if character == '\n' {
                line += 1;
                self.rows.push((at, line));
                column = 0;
            }
        }
    }

    /// The position in the text of a row on the screen.
    pub fn offset_at(&self, row: usize) -> Option<usize> {
        let start = self.rows.get(self.top + row)?.0;
        Some(start as usize)
    }

    /// Draw the part around `offset`, with what starts there lit up.
    pub fn draw(&mut self, text: &[u16], offset: usize, frame: &mut Frame, area: Rect) {
        // The number of lines decides how wide the numbers are, and that how much room is
        // left for text. More lines than this are rare enough to be drawn off by one.
        let digits = 5;
        let width = usize::from(area.width).saturating_sub(digits + 2);
        self.wrap(text, width);
        let height = usize::from(area.height);
        let row = self
            .rows
            .partition_point(|&(start, _)| start as usize <= offset)
            - 1;
        if row < self.top || row >= self.top + height {
            self.top = row.saturating_sub(height / 3);
        }
        self.top = self.top.min(self.rows.len().saturating_sub(height));
        let lit = offset..offset + extent(&text[offset.min(text.len())..]);

        let mut rows = Vec::with_capacity(height);
        let last = self.rows.len().min(self.top + height);
        for at in self.top..last {
            let (start, line) = self.rows[at];
            let end = self
                .rows
                .get(at + 1)
                .map_or(text.len(), |next| next.0 as usize);
            let continued = at > 0 && self.rows[at - 1].1 == line;
            let number = match continued {
                true => format!("{:>digits$}  ", "·"),
                false => format!("{line:>digits$}  "),
            };
            let number_style = match at == row {
                true => Style::new().add_modifier(Modifier::BOLD),
                false => theme::dim(),
            };
            let mut spans = vec![Span::styled(number, number_style)];
            let start = start as usize;
            let middle = lit.start.clamp(start, end)..lit.end.clamp(start, end);
            for (part, style) in [
                (start..middle.start, Style::new()),
                (
                    middle.clone(),
                    Style::new().add_modifier(Modifier::REVERSED),
                ),
                (middle.end..end, Style::new()),
            ] {
                let part = decode(&text[part]).filter(|&character| character != '\n');
                spans.push(Span::styled(
                    part.map(|character| shown(character).0).collect::<String>(),
                    style,
                ));
            }
            rows.push(Line::from(spans));
        }
        frame.render_widget(Paragraph::new(rows), area);
    }
}

/// How long the word, string or sign at the start of a text is.
fn extent(text: &[u16]) -> usize {
    let is_word = |unit: &u16| {
        char::from_u32((*unit).into()).is_none_or(|c| c.is_alphanumeric() || "+-._$".contains(c))
    };
    match text.first() {
        None => 0,
        Some(&quote @ (0x22 | 0x27)) => {
            let mut escaped = false;
            let end = text[1..].iter().position(|&unit| {
                let is_end = !escaped && unit == quote || unit == 10;
                escaped = !escaped && unit == 0x5c;
                is_end
            });
            end.map_or(text.len(), |end| end + 2)
        }
        Some(_) => text.iter().take_while(|unit| is_word(unit)).count().max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn text_is_wrapped_and_lines_keep_their_numbers() {
        let mut view = SourceView::default();
        view.wrap(&units("abcdef\n日本語\n"), 4);
        assert_eq!(view.rows, [(0, 1), (4, 1), (7, 2), (9, 2), (11, 3)]);
        assert_eq!(view.offset_at(2), Some(7));
        assert_eq!(view.offset_at(9), None);
    }

    #[test]
    fn what_starts_somewhere_is_lit_as_a_whole() {
        let at = |text: &str| extent(&units(text));
        assert_eq!(at(r#""a\"b": 1"#), 6);
        assert_eq!(at("'it"), 3);
        assert_eq!(at("-1.5e+3, 2"), 7);
        assert_eq!(at("True}"), 4);
        assert_eq!((at("{}"), at("")), (1, 0));
    }
}
