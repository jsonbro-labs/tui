//! The settings a user keeps in a file.

use crate::history::Limits;
use crate::icons::Icons;
use crate::theme::{Colors, Preset, Theme};
use crate::{files, text};
use jsonbro_core::SearchScope;
use serde::{Deserialize, Deserializer, de::Error};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Every setting with what it is without a file, ready to be changed.
const TEMPLATE: &str = include_str!("config.yaml");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(deserialize_with = "indent")]
    pub indent: u8,
    pub strict: bool,
    pub history: bool,
    history_entries: usize,
    history_entry_kb: usize,
    history_total_mb: usize,
    pub array_align_budget: usize,
    pub mouse: bool,
    pub line_numbers: bool,
    pub show_source: bool,
    pub visual: Visual,
    #[serde(deserialize_with = "split")]
    pub split: u16,
    pub search: Scope,
    pub icons: Icons,
    theme: Preset,
    /// Absent too when all colors below it are commented out.
    colors: Option<Colors>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            indent: 2,
            strict: false,
            history: true,
            history_entries: 50,
            history_entry_kb: 128,
            history_total_mb: 5,
            array_align_budget: 1_000_000,
            mouse: true,
            line_numbers: true,
            show_source: false,
            visual: Visual::Tree,
            split: 50,
            search: Scope::All,
            icons: Icons::Unicode,
            theme: Preset::default(),
            colors: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visual {
    Tree,
    Graph,
}

/// What a search looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    All,
    Keys,
    Values,
}
impl From<Scope> for SearchScope {
    fn from(scope: Scope) -> Self {
        match scope {
            Scope::All => Self::All,
            Scope::Keys => Self::Keys,
            Scope::Values => Self::Values,
        }
    }
}

fn split<'de, D: Deserializer<'de>>(source: D) -> Result<u16, D::Error> {
    let number = u16::deserialize(source).ok();
    let number = number.filter(|percent| (20..=80).contains(percent));
    number.ok_or_else(|| D::Error::custom("the split is a number from 20 to 80"))
}

fn indent<'de, D: Deserializer<'de>>(source: D) -> Result<u8, D::Error> {
    let number = u8::deserialize(source).ok().filter(|spaces| *spaces <= 16);
    number.ok_or_else(|| D::Error::custom("the indent is a number from 0 to 16"))
}

impl Config {
    /// Read a file, or the one in the usual place if there is one.
    pub fn load(file: Option<&Path>) -> Result<Self, String> {
        let usual = match file {
            Some(_) => None,
            None => default_file(),
        };
        let Some(path) = file.or(usual.as_deref()) else {
            return Ok(Self::default());
        };
        let error = |error: &dyn ToString| format!("{}: {}", files::short(path), error.to_string());
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|problem| error(&problem)),
            Err(problem) if problem.kind() == ErrorKind::NotFound && file.is_none() => {
                Ok(Self::default())
            }
            Err(problem) => Err(error(&problem)),
        }
    }

    fn parse(text: &str) -> Result<Self, String> {
        serde_saphyr::from_str(text).map_err(|error| {
            // It quotes the file over several lines.
            let error = error.to_string();
            let lines: Vec<_> = error.lines().map(text::printable).collect();
            lines.join("\n").trim_start_matches("error: ").into()
        })
    }

    /// How much of the history to keep.
    pub fn limits(&self) -> Limits {
        Limits {
            entries: self.history_entries,
            entry_size: self.history_entry_kb.saturating_mul(1024),
            total_size: self.history_total_mb.saturating_mul(1024 * 1024),
        }
    }

    pub fn theme(&self) -> Theme {
        let theme = self.theme.theme();
        self.colors.as_ref().map_or(theme, |own| theme.with(own))
    }
}

/// Where the settings of this user are.
fn default_file() -> Option<PathBuf> {
    let folder = files::user_folder("APPDATA", "XDG_CONFIG_HOME", ".config")?.join("jsonbro");
    // Both endings are common, and one that is not read would be hard to notice.
    let other = folder.join("config.yml");
    let file = folder.join("config.yaml");
    Some(if !file.exists() && other.exists() {
        other
    } else {
        file
    })
}

/// Write a file that has every setting in it, unless there is one.
pub fn create(file: Option<&Path>) -> Result<PathBuf, String> {
    let path = match file {
        Some(file) => file.to_owned(),
        None => default_file().ok_or("there is no home folder")?,
    };
    let write = || -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        files::create(&path, TEMPLATE)
    };
    match write() {
        Ok(()) => Ok(path),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Err(format!("{} is there already", files::short(&path)))
        }
        Err(error) => Err(format!("{}: {error}", files::short(&path))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    fn error(text: &str) -> String {
        Config::parse(text).unwrap_err()
    }

    #[test]
    fn the_template_holds_every_setting_as_it_is_without_a_file() {
        assert_eq!(Config::parse(TEMPLATE), Ok(Config::default()));
        // Prose has one space after the #. Settings have none, and colors two.
        let is_setting = |line: &&str| {
            let rest = line.strip_prefix('#');
            rest.is_some_and(|rest| !rest.starts_with(' ') || rest.starts_with("  "))
        };
        let settings: Vec<_> = TEMPLATE.lines().filter(is_setting).collect();
        let text = settings.join("\n").replace("\n#", "\n");
        let config = Config::parse(&text[1..]).unwrap();
        assert_eq!(config.theme(), Config::default().theme());
        let colors = config.colors.clone().unwrap();
        // A color that is missing from the template is a `None`.
        assert!(!format!("{colors:?}").contains("None"), "{colors:?}");
        let colors = None;
        assert_eq!(Config { colors, ..config }, Config::default());
        // Leaving out a setting would not be noticed above. An unknown one lists them all.
        let error = error("?: 1");
        let known = error.lines().next().unwrap().split("one of ").nth(1);
        let known: Vec<_> = known.unwrap().split(", ").collect();
        assert!(known.len() > 10, "{known:?}");
        for name in known {
            let name = name.trim_matches('`');
            assert!(
                text.contains(&format!("\n{name}:")) || name == "indent",
                "{name}"
            );
        }
    }

    #[test]
    fn colors_change_the_chosen_theme() {
        let text = "theme: dracula\ncolors:\n  key: \"#0a0B0c\"\n  string: light-blue\n  \
                    number: 208\n  background: default\n";
        let theme = Config::parse(text).unwrap().theme();
        let dracula = Preset::Dracula.theme();
        assert_eq!(theme.key, Color::Rgb(10, 11, 12));
        assert_eq!(theme.string, Color::LightBlue);
        assert_eq!(theme.number, Color::Indexed(208));
        assert_eq!(theme.background, Color::Reset);
        assert_eq!(theme.text, dracula.text);
        for empty in ["", "# nothing\n", "colors:\n", "colors:\n  # key: red\n"] {
            assert_eq!(Config::parse(empty), Ok(Config::default()));
        }
    }

    #[test]
    fn mistakes_are_explained_where_they_are() {
        let unquoted = error("colors:\n  key: #ff0000\n");
        assert!(unquoted.contains("needs quotes"), "{unquoted}");
        assert!(unquoted.starts_with("line 2 column"), "{unquoted}");
        for (text, expected) in [
            ("colors:\n  key: blu\n", "`blu` is not a color"),
            ("colors:\n  key: 256\n", "`256` is not a color"),
            ("colors:\n  kye: blue\n", "unknown field `kye`"),
            ("indnt: 2\n", "unknown field `indnt`"),
            ("theme: solar\n", "`gruvbox-dark`"),
            ("indent: 17\n", "from 0 to 16"),
            ("indent: two\n", "from 0 to 16"),
            ("split: 90\n", "from 20 to 80"),
            ("icons: emoji\n", "`nerd`"),
            ("history_entries: -1\n", "line 1"),
            ("visual: map\n", "`graph`"),
            ("strict: maybe\n", "line 1"),
        ] {
            let error = error(text);
            assert!(error.contains(expected), "{text}: {error}");
            assert!(error.starts_with("line "), "{error}");
        }
        assert!(!error("\"\u{1b}[31m\": 1\n").contains('\u{1b}'));
    }

    #[test]
    fn only_a_file_that_was_named_has_to_be_there() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new/config.yaml");
        assert!(Config::load(Some(&path)).is_err());
        assert_eq!(create(Some(&path)).as_ref(), Ok(&path));
        assert_eq!(Config::load(Some(&path)), Ok(Config::default()));
        fs::write(&path, "indent: 4\n").unwrap();
        // The user's own is never written over.
        assert!(create(Some(&path)).is_err());
        assert_eq!(Config::load(Some(&path)).unwrap().indent, 4);
    }
}
