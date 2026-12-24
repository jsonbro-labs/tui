//! Colors. They are the terminal's own sixteen, so they follow its theme.

use jsonbro_core::{Change, LineTokenKind, NodeType};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType};
use std::sync::LazyLock;

pub const ACCENT: Color = Color::Blue;

pub const ADDED: Color = Color::Green;
pub const REMOVED: Color = Color::Red;
pub const MODIFIED: Color = Color::Yellow;

pub fn token(kind: LineTokenKind) -> Style {
    match kind {
        LineTokenKind::Key => key(),
        LineTokenKind::String => value(NodeType::String),
        LineTokenKind::Number => value(NodeType::Number),
        LineTokenKind::Boolean => value(NodeType::Boolean),
        LineTokenKind::Null => value(NodeType::Null),
        LineTokenKind::Brace
        | LineTokenKind::Bracket
        | LineTokenKind::Colon
        | LineTokenKind::Comma => dim(),
    }
}

pub fn key() -> Style {
    Style::new().fg(Color::Cyan)
}

pub fn value(kind: NodeType) -> Style {
    match kind {
        NodeType::String => Style::new().fg(Color::Green),
        NodeType::Number => Style::new().fg(Color::Yellow),
        NodeType::Boolean | NodeType::Null => Style::new().fg(Color::Magenta),
        NodeType::Object | NodeType::Array => dim(),
    }
}

pub fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

pub fn found(current: bool) -> Style {
    let style = Style::new().fg(Color::Black);
    if current {
        // Underlined too, for terminals without colors.
        style
            .bg(Color::LightYellow)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else if has_colors() {
        style.bg(Color::Yellow)
    } else {
        style.add_modifier(Modifier::REVERSED)
    }
}

/// The selected row of a list, laid over its own colors.
pub fn selected(active: bool) -> Style {
    let style = Style::new()
        .add_modifier(Modifier::BOLD)
        .remove_modifier(Modifier::DIM);
    match active {
        // Colors are left out if the user does not want any.
        _ if !has_colors() => style.add_modifier(Modifier::REVERSED),
        true => style.fg(Color::White).bg(ACCENT),
        false => style.fg(Color::White).bg(Color::DarkGray),
    }
}

/// Whether there are colors: see <https://no-color.org>.
pub fn has_colors() -> bool {
    static ANY: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty()));
    *ANY
}

pub fn change(change: &Change) -> (&'static str, Color) {
    match change {
        Change::Added { .. } => ("+", ADDED),
        Change::Removed { .. } => ("−", REMOVED),
        Change::Modified { .. } => ("~", MODIFIED),
    }
}

/// The frame around a pane.
pub fn pane<'a>(title: impl Into<Line<'a>>, active: bool) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if active {
            Style::new().fg(ACCENT)
        } else {
            dim()
        })
        .title(title)
}
