//! Colors. Unless the user chooses others they are the terminal's own, so they follow its theme.

use crate::icons::{self, Icon};
use jsonbro_core::{Change, LineTokenKind, NodeType};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};
use serde::{Deserialize, Deserializer, de};
use std::cell::Cell;
use std::fmt;

/// Define the colors of a theme, and the ones a user can choose instead.
macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct Theme {
            $($(#[$doc])* pub $name: Color,)*
        }
        impl Theme {
            /// The theme with the colors a user chose.
            pub fn with(self, colors: &Colors) -> Self {
                Self { $($name: colors.$name.unwrap_or(self.$name),)* }
            }
            fn map(self, change: impl Fn(Color) -> Color) -> Self {
                Self { $($name: change(self.$name),)* }
            }
        }

        #[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct Colors {
            $(#[serde(deserialize_with = "color")] $name: Option<Color>,)*
        }
    };
}

colors! {
    text,
    background,
    /// Behind the lines at the top and the bottom, keys, and the line the cursor is on.
    surface,
    /// Frames, punctuation, hints. If it is the default, text is dimmed instead.
    muted,
    /// What is active: its frame, the cursor, keys to press.
    accent,
    /// Behind the selected row.
    selection,
    /// Behind the selected row of a pane that is not active.
    inactive_selection,
    selection_text,
    key,
    string,
    number,
    /// `true`, `false` and `null`.
    literal,
    added,
    removed,
    modified,
    success,
    warning,
    error,
    /// Behind what a search found.
    found,
    current_found,
    found_text,
}

/// The themes that can be chosen by name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    #[default]
    Terminal,
    CatppuccinMocha,
    Dracula,
    GruvboxDark,
    GithubLight,
}
impl Preset {
    pub fn theme(self) -> Theme {
        match self {
            Self::Terminal => TERMINAL,
            Self::CatppuccinMocha => CATPPUCCIN_MOCHA,
            Self::Dracula => DRACULA,
            Self::GruvboxDark => GRUVBOX_DARK,
            Self::GithubLight => GITHUB_LIGHT,
        }
    }
}

const TERMINAL: Theme = Theme {
    text: Color::Reset,
    background: Color::Reset,
    surface: Color::Reset,
    muted: Color::Reset,
    accent: Color::Blue,
    selection: Color::Blue,
    inactive_selection: Color::DarkGray,
    selection_text: Color::White,
    key: Color::Cyan,
    string: Color::Green,
    number: Color::Yellow,
    literal: Color::Magenta,
    added: Color::Green,
    removed: Color::Red,
    modified: Color::Yellow,
    success: Color::Green,
    warning: Color::Yellow,
    error: Color::Red,
    found: Color::Yellow,
    current_found: Color::LightYellow,
    found_text: Color::Black,
};

const CATPPUCCIN_MOCHA: Theme = Theme {
    text: rgb(0xcdd6f4),
    background: rgb(0x1e1e2e),
    surface: rgb(0x2a2b3d),
    muted: rgb(0x7f849c),
    accent: rgb(0x89b4fa),
    selection: rgb(0x45475a),
    inactive_selection: rgb(0x313244),
    selection_text: rgb(0xcdd6f4),
    key: rgb(0x89b4fa),
    string: rgb(0xa6e3a1),
    number: rgb(0xfab387),
    literal: rgb(0xcba6f7),
    added: rgb(0xa6e3a1),
    removed: rgb(0xf38ba8),
    modified: rgb(0xf9e2af),
    success: rgb(0xa6e3a1),
    warning: rgb(0xf9e2af),
    error: rgb(0xf38ba8),
    found: rgb(0xf9e2af),
    current_found: rgb(0xfab387),
    found_text: rgb(0x1e1e2e),
};

const DRACULA: Theme = Theme {
    text: rgb(0xf8f8f2),
    background: rgb(0x282a36),
    surface: rgb(0x343746),
    muted: rgb(0x7283b5),
    accent: rgb(0xbd93f9),
    selection: rgb(0x44475a),
    inactive_selection: rgb(0x363948),
    selection_text: rgb(0xf8f8f2),
    key: rgb(0x8be9fd),
    string: rgb(0xf1fa8c),
    number: rgb(0xbd93f9),
    literal: rgb(0xff79c6),
    added: rgb(0x50fa7b),
    removed: rgb(0xff5555),
    modified: rgb(0xffb86c),
    success: rgb(0x50fa7b),
    warning: rgb(0xffb86c),
    error: rgb(0xff5555),
    found: rgb(0xffb86c),
    current_found: rgb(0x50fa7b),
    found_text: rgb(0x282a36),
};

const GRUVBOX_DARK: Theme = Theme {
    text: rgb(0xebdbb2),
    background: rgb(0x282828),
    surface: rgb(0x32302f),
    muted: rgb(0x928374),
    accent: rgb(0xfe8019),
    selection: rgb(0x504945),
    inactive_selection: rgb(0x3c3836),
    selection_text: rgb(0xfbf1c7),
    key: rgb(0x83a598),
    string: rgb(0xb8bb26),
    number: rgb(0xd3869b),
    literal: rgb(0xfe8019),
    added: rgb(0xb8bb26),
    removed: rgb(0xfb4934),
    modified: rgb(0xfabd2f),
    success: rgb(0xb8bb26),
    warning: rgb(0xfabd2f),
    error: rgb(0xfb4934),
    found: rgb(0xfabd2f),
    current_found: rgb(0xfe8019),
    found_text: rgb(0x282828),
};

const GITHUB_LIGHT: Theme = Theme {
    text: rgb(0x1f2328),
    background: rgb(0xffffff),
    surface: rgb(0xeff2f5),
    muted: rgb(0x59636e),
    accent: rgb(0x0969da),
    selection: rgb(0x0969da),
    inactive_selection: rgb(0x59636e),
    selection_text: rgb(0xffffff),
    key: rgb(0x116329),
    string: rgb(0x0a3069),
    number: rgb(0x0550ae),
    literal: rgb(0xcf222e),
    added: rgb(0x1a7f37),
    removed: rgb(0xcf222e),
    modified: rgb(0x9a6700),
    success: rgb(0x1a7f37),
    warning: rgb(0x9a6700),
    error: rgb(0xcf222e),
    found: rgb(0xfff8c5),
    current_found: rgb(0xffb77c),
    found_text: rgb(0x1f2328),
};

const fn rgb(hex: u32) -> Color {
    Color::from_u32(hex)
}

/// Read a color: a name, a number of the terminal's palette, or `#rrggbb`.
fn color<'de, D: Deserializer<'de>>(source: D) -> Result<Option<Color>, D::Error> {
    struct Reader;
    impl de::Visitor<'_> for Reader {
        type Value = Color;
        fn expecting(&self, out: &mut fmt::Formatter) -> fmt::Result {
            out.write_str("a color")
        }
        fn visit_str<E: de::Error>(self, text: &str) -> Result<Color, E> {
            if text == "default" {
                return Ok(Color::Reset);
            }
            text.parse().map_err(|_| {
                E::custom(format!(
                    "`{text}` is not a color. Use a name such as blue or light-blue, a number \
                     from 0 to 255, \"#rrggbb\", or default"
                ))
            })
        }
        fn visit_u64<E: de::Error>(self, number: u64) -> Result<Color, E> {
            self.visit_str(&number.to_string())
        }
        fn visit_unit<E: de::Error>(self) -> Result<Color, E> {
            // YAML takes everything after ` #` for a comment.
            Err(E::custom(
                "there is no color here. One that starts with # needs quotes: \"#rrggbb\"",
            ))
        }
    }
    source.deserialize_any(Reader).map(Some)
}

/// The closest of the 256 colors every terminal has. The first 16 are the user's own, so
/// nothing is known of them.
fn indexed(color: Color) -> Color {
    let Color::Rgb(red, green, blue) = color else {
        return color;
    };
    let distance = |index: &u8| {
        let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
        let [r, g, b] = match index - 16 {
            cube @ 0..216 => [cube / 36, cube / 6 % 6, cube % 6].map(level),
            gray => [8 + 10 * (gray - 216); 3],
        };
        let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).pow(2);
        square(r, red) + square(g, green) + square(b, blue)
    };
    let closest = (16..=255).min_by_key(distance);
    closest.map_or(color, Color::Indexed)
}

thread_local! {
    /// The theme, or none for no colors at all. Everything is drawn from one thread.
    static CURRENT: Cell<Option<Theme>> = const { Cell::new(Some(TERMINAL)) };
}

/// Choose the theme, before anything is drawn.
pub fn choose(theme: Theme) {
    let variable = |name| std::env::var(name).unwrap_or_default();
    // See <https://no-color.org>.
    if !variable("NO_COLOR").is_empty() {
        return CURRENT.set(None);
    }
    // Windows does not say, but its terminals can.
    let has_all = cfg!(windows) || ["truecolor", "24bit"].contains(&&*variable("COLORTERM"));
    CURRENT.set(Some(if has_all { theme } else { theme.map(indexed) }));
}

pub fn get() -> Theme {
    CURRENT.get().unwrap_or(TERMINAL)
}

fn has_colors() -> bool {
    CURRENT.get().is_some()
}

/// Give everything that was drawn without a color of its own the theme's.
pub fn finish(buffer: &mut Buffer) {
    let Some(theme) = CURRENT.get() else {
        // The backend leaves colors out itself, but loses bold and the like then.
        let plain = Style::new().fg(Color::Reset).bg(Color::Reset);
        return buffer.set_style(buffer.area, plain);
    };
    for cell in &mut buffer.content {
        if cell.fg == Color::Reset {
            cell.fg = theme.text;
            if cell.modifier.contains(Modifier::DIM) && theme.muted != Color::Reset {
                cell.modifier.remove(Modifier::DIM);
                cell.fg = theme.muted;
            }
        }
        if cell.bg == Color::Reset {
            cell.bg = theme.background;
        }
    }
}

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
    Style::new().fg(get().key)
}

pub fn value(kind: NodeType) -> Style {
    match kind {
        NodeType::String => Style::new().fg(get().string),
        NodeType::Number => Style::new().fg(get().number),
        NodeType::Boolean | NodeType::Null => Style::new().fg(get().literal),
        NodeType::Object | NodeType::Array => dim(),
    }
}

/// Becomes the theme's muted color in `finish`.
pub fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

pub fn found(current: bool) -> Style {
    let style = Style::new().fg(get().found_text);
    if current {
        // Underlined too, for terminals without colors.
        style
            .bg(get().current_found)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else if has_colors() {
        style.bg(get().found)
    } else {
        style.add_modifier(Modifier::REVERSED)
    }
}

/// The selected row of a list, laid over its own colors.
pub fn selected(active: bool) -> Style {
    let style = Style::new()
        .add_modifier(Modifier::BOLD)
        .remove_modifier(Modifier::DIM);
    let theme = get();
    match active {
        // Colors are left out if the user does not want any.
        _ if !has_colors() => style.add_modifier(Modifier::REVERSED),
        true => style.fg(theme.selection_text).bg(theme.selection),
        false => style.fg(theme.selection_text).bg(theme.inactive_selection),
    }
}

pub fn change(change: &Change) -> (Icon, Color) {
    match change {
        Change::Added { .. } => (Icon::Added, get().added),
        Change::Removed { .. } => (Icon::Removed, get().removed),
        Change::Modified { .. } => (Icon::Modified, get().modified),
    }
}

/// The icon of a kind of value, in its color.
pub fn kind(kind: NodeType) -> Span<'static> {
    let accent = Style::new().fg(get().accent);
    let (icon, style) = match kind {
        NodeType::Object => (Icon::Object, accent),
        NodeType::Array => (Icon::Array, accent),
        NodeType::String => (Icon::String, value(kind)),
        NodeType::Number => (Icon::Number, value(kind)),
        NodeType::Boolean => (Icon::Boolean, value(kind)),
        NodeType::Null => (Icon::Null, value(kind)),
    };
    Span::styled(icon.space(), style)
}

/// Behind bars and the line the cursor is on.
pub fn surface() -> Style {
    Style::new().bg(get().surface)
}

/// A key to press, as a cap.
pub fn key_cap(key: &str) -> Span<'static> {
    let style = surface().fg(get().accent).add_modifier(Modifier::BOLD);
    Span::styled(format!(" {key} "), style)
}

/// A filled label.
pub fn pill(text: &str, color: Color) -> Vec<Span<'static>> {
    let theme = get();
    let color = if color == Color::Reset {
        theme.accent
    } else {
        color
    };
    let filled = Style::new().add_modifier(Modifier::BOLD);
    let filled = match (has_colors(), theme.background) {
        (false, _) => filled.add_modifier(Modifier::REVERSED),
        // What the terminal has behind its text is not known. Its colors are all light.
        (true, Color::Reset) => filled.fg(Color::Black).bg(color),
        (true, background) => filled.fg(background).bg(color),
    };
    match icons::ends() {
        Some([left, right]) => vec![
            Span::styled(left, Style::new().fg(color)),
            Span::styled(text.to_owned(), filled),
            Span::styled(right, Style::new().fg(color)),
        ],
        None => vec![Span::styled(format!(" {text} "), filled)],
    }
}

/// The frame around a pane.
pub fn pane<'a>(title: impl Into<Line<'a>>, active: bool) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if active {
            Style::new().fg(get().accent)
        } else {
            dim()
        })
        .title(title)
}

/// Choose a theme in which each color is another one, and none is one of the terminal's.
#[cfg(test)]
pub fn choose_distinct() -> Vec<Color> {
    let next = Cell::new(100);
    let theme = TERMINAL.map(|_| Color::Indexed(next.replace(next.get() + 1)));
    CURRENT.set(Some(theme));
    (100..next.get()).map(Color::Indexed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Preset; 4] = [
        Preset::CatppuccinMocha,
        Preset::Dracula,
        Preset::GruvboxDark,
        Preset::GithubLight,
    ];

    /// How well one color can be read on another, as WCAG defines it.
    fn contrast(one: Color, other: Color) -> f64 {
        let luminance = |color| {
            let Color::Rgb(red, green, blue) = color else {
                panic!("{color} is not known");
            };
            let [red, green, blue] = [red, green, blue].map(|part| {
                let part = f64::from(part) / 255.0;
                match part <= 0.04045 {
                    true => part / 12.92,
                    false => ((part + 0.055) / 1.055).powf(2.4),
                }
            });
            0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
        };
        let (one, other) = (luminance(one), luminance(other));
        one.max(other) / one.min(other)
    }

    #[test]
    fn every_theme_can_be_read() {
        for preset in ALL {
            let theme = preset.theme();
            let on = |back: Color, least: f64, colors: &[Color]| {
                for color in colors {
                    let found = contrast(*color, back);
                    assert!(
                        found >= least,
                        "{preset:?}: {color} on {back} has {found:.1}"
                    );
                }
            };
            on(theme.background, 7.0, &[theme.text]);
            let values = [theme.key, theme.string, theme.number, theme.literal];
            on(theme.background, 4.5, &values);
            let signs = [theme.added, theme.removed, theme.modified, theme.accent];
            on(theme.background, 4.0, &signs);
            on(
                theme.background,
                4.0,
                &[theme.success, theme.warning, theme.error],
            );
            on(theme.background, 3.5, &[theme.muted]);
            on(theme.surface, 3.0, &[theme.muted, theme.accent]);
            on(theme.surface, 7.0, &[theme.text]);
            on(theme.found_text, 4.5, &[theme.found, theme.current_found]);
            on(
                theme.selection_text,
                4.5,
                &[theme.selection, theme.inactive_selection],
            );
        }
    }

    #[test]
    fn without_all_colors_the_closest_ones_are_used() {
        assert_eq!(indexed(Color::Rgb(255, 0, 0)), Color::Indexed(196));
        assert_eq!(indexed(Color::Rgb(0x28, 0x28, 0x28)), Color::Indexed(235));
        assert_eq!(indexed(Color::Rgb(95, 135, 175)), Color::Indexed(67));
        assert_eq!(indexed(Color::Rgb(255, 255, 255)), Color::Indexed(231));
        // What the terminal decides stays with it.
        assert_eq!(TERMINAL.map(indexed), TERMINAL);
        for preset in ALL {
            let theme = preset.theme().map(indexed);
            assert_ne!(theme.text, theme.background);
            assert_ne!(theme.selection, theme.background, "{preset:?}");
        }
    }

    #[test]
    fn what_has_no_color_gets_the_theme_s() {
        let draw = |theme| {
            CURRENT.set(theme);
            let mut buffer = Buffer::with_lines(["abc"]);
            buffer[(1, 0)].set_style(dim());
            buffer[(2, 0)].set_style(dim().fg(Color::Red));
            finish(&mut buffer);
            buffer
        };
        let theme = DRACULA;
        let drawn = draw(Some(theme));
        assert_eq!(drawn[(0, 0)].fg, theme.text);
        assert_eq!(drawn[(1, 0)].fg, theme.muted);
        assert!(!drawn[(1, 0)].modifier.contains(Modifier::DIM));
        assert_eq!(drawn[(2, 0)].fg, Color::Red);
        assert!(drawn.content.iter().all(|cell| cell.bg == theme.background));
        // The terminal's own colors are left to it.
        let drawn = draw(Some(TERMINAL));
        assert_eq!(drawn[(1, 0)].fg, Color::Reset);
        assert!(drawn[(1, 0)].modifier.contains(Modifier::DIM));
        assert_eq!(draw(None)[(2, 0)].fg, Color::Reset);
    }
}
