//! Text as the terminal shows it: widths, cutting to size, and a one-line editor.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jsonbro_core::JsString;
use unicode_width::UnicodeWidthChar;

/// Text that cannot move the cursor or change the terminal's state.
pub fn printable(text: &str) -> String {
    text.replace(char::is_control, "\u{fffd}")
}

/// A character as it can be printed, and its width. JSON may hold C1 controls unescaped.
pub fn shown(character: char) -> (char, usize) {
    match character.width() {
        Some(width) => (character, width),
        None if character == '\t' => (' ', 1),
        None => (char::REPLACEMENT_CHARACTER, 1),
    }
}

/// Decode UTF-16 for display.
pub fn decode(text: &[u16]) -> impl Iterator<Item = char> + '_ {
    char::decode_utf16(text.iter().copied()).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
}

/// Screen columns a text takes.
pub fn columns(text: &[u16]) -> usize {
    decode(text).map(|character| shown(character).1).sum()
}

/// Screen columns a string takes.
pub fn width(text: &str) -> usize {
    text.chars().map(|character| shown(character).1).sum()
}

/// The start of a text, with a mark if something is missing. Reads no further than needed.
pub fn fit_start(text: impl Iterator<Item = char>, room: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    // Where to cut to leave a column for the mark.
    let mut cut = 0;
    for character in text {
        let (glyph, glyph_width) = shown(character);
        if used + glyph_width > room {
            out.truncate(cut);
            if room > 0 {
                out.push('…');
            }
            return out;
        }
        out.push(glyph);
        used += glyph_width;
        if used < room {
            cut = out.len();
        }
    }
    out
}

/// The end of a text, which says more about a path than its start.
pub fn fit_end(text: &str, room: usize) -> String {
    if width(text) <= room {
        return text.to_owned();
    }
    let mut left = room.saturating_sub(1);
    let mut start = text.len();
    for (at, character) in text.char_indices().rev() {
        let character_width = shown(character).1;
        if character_width > left {
            break;
        }
        left -= character_width;
        start = at;
    }
    if room == 0 {
        return String::new();
    }
    format!("…{}", &text[start..])
}

/// A property name with JSON's escapes, and without its quotes unless it is empty.
pub fn name(key: &JsString) -> String {
    let json = key.to_json();
    if json.len() == 2 {
        return json;
    }
    printable(&json[1..json.len() - 1])
}

/// `1 line`, `2 lines`, `12,345 lines`.
pub fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(count), if count == 1 { one } else { many })
}

/// A number with commas between thousands.
pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A size in bytes, rounded for reading.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// One line of editable text.
#[derive(Default)]
pub struct Field {
    pub text: String,
    /// Byte position, always between two characters.
    cursor: usize,
}
impl Field {
    pub fn new(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
        }
    }

    pub fn set(&mut self, text: String) {
        *self = Self::new(text);
    }

    /// Insert at the cursor, keeping to one line.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace(['\r', '\n'], " ");
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }

    /// Handle an editing key. Returns whether the text changed.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        let before = self.text.len();
        let previous = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(at, _)| at);
        let next = self.text[self.cursor..]
            .chars()
            .next()
            .map(|character| self.cursor + character.len_utf8());
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('a') => self.cursor = 0,
                KeyCode::Char('e') => self.cursor = self.text.len(),
                KeyCode::Char('u') => self.remove(0),
                KeyCode::Char('w') => {
                    let kept = self.text[..self.cursor].trim_end_matches([' ', '/']);
                    self.remove(kept.rfind([' ', '/']).map_or(0, |at| at + 1));
                }
                _ => {}
            }
            return self.text.len() != before;
        }
        match key.code {
            KeyCode::Char(typed) => {
                self.text.insert(self.cursor, typed);
                self.cursor += typed.len_utf8();
            }
            KeyCode::Backspace => self.remove(previous.unwrap_or(0)),
            KeyCode::Delete => {
                if let Some(next) = next {
                    self.text.replace_range(self.cursor..next, "");
                }
            }
            KeyCode::Left => self.cursor = previous.unwrap_or(0),
            KeyCode::Right => self.cursor = next.unwrap_or(self.cursor),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            _ => {}
        }
        self.text.len() != before
    }

    /// Remove from `start` to the cursor.
    fn remove(&mut self, start: usize) {
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
    }

    /// What fits in `room` columns, and the column of the cursor in it.
    pub fn view(&self, room: usize) -> (String, usize) {
        let mut start = 0;
        let mut column = width(&self.text[..self.cursor]);
        for (at, character) in self.text.char_indices() {
            if column < room.max(1) {
                break;
            }
            column -= shown(character).1;
            start = at + character.len_utf8();
        }
        (fit_start(self.text[start..].chars(), room), column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_controls_are_not_printed() {
        assert_eq!(printable("a\u{1b}[2J\u{9b}b"), "a\u{fffd}[2J\u{fffd}b");
    }

    #[test]
    fn long_text_is_cut_to_the_room_there_is() {
        let start = |text: &str, room| fit_start(text.chars(), room);
        assert_eq!(start("abcdef", 6), "abcdef");
        assert_eq!(start("abcdef", 5), "abcd…");
        assert_eq!(start("日本語", 5), "日本…");
        assert_eq!(start("日本語", 4), "日…");
        assert_eq!(start("abc", 0), "");
        assert_eq!(fit_end("$.users.name", 12), "$.users.name");
        assert_eq!(fit_end("$.users.name", 11), "…users.name");
        assert_eq!(fit_end("$.a", 1), "…");
        assert_eq!(fit_end("$.a", 0), "");
    }

    #[test]
    fn thousands_are_grouped() {
        assert_eq!(
            [grouped(0), grouped(999), grouped(1000)],
            ["0", "999", "1,000"]
        );
        assert_eq!(counted(1_234_567, "a", "b"), "1,234,567 b");
    }

    #[test]
    fn a_field_edits_around_wide_characters() {
        let press = |field: &mut Field, code| field.key(KeyEvent::from(code));
        let mut field = Field::new("a日b".into());
        press(&mut field, KeyCode::Left);
        press(&mut field, KeyCode::Backspace);
        press(&mut field, KeyCode::Char('é'));
        assert_eq!(field.text, "aéb");
        press(&mut field, KeyCode::Delete);
        assert_eq!(field.text, "aé");
        assert!(!press(&mut field, KeyCode::Delete));
        field.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(field.text, "");
    }

    #[test]
    fn a_field_keeps_its_cursor_on_view() {
        let mut field = Field::new("0123456789".into());
        assert_eq!(field.view(20), ("0123456789".into(), 10));
        assert_eq!(field.view(5), ("6789".into(), 4));
        field.key(KeyEvent::from(KeyCode::Home));
        assert_eq!(field.view(5), ("0123…".into(), 0));
    }
}
