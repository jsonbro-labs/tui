//! Icons: plain symbols, or the ones of a Nerd Font if the user has one.

use serde::Deserialize;
use std::cell::Cell;

/// Which icons to use. A program cannot find out what a terminal's font has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icons {
    #[default]
    Unicode,
    Nerd,
    None,
}

thread_local! {
    static CURRENT: Cell<Icons> = const { Cell::new(Icons::Unicode) };
}

/// Choose the icons, before anything is drawn.
pub fn choose(icons: Icons) {
    CURRENT.set(icons);
}

/// Define the icons, each as a symbol most fonts have and as one of a Nerd Font.
macro_rules! icons {
    ($($name:ident $plain:literal $nerd:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($name,)*
        }
        impl Icon {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)*];

            const fn both(self) -> [&'static str; 2] {
                match self {
                    $(Self::$name => [$plain, $nerd],)*
                }
            }
        }
    };
}

// The plain ones are one column wide and have no colored variant, which some terminals would
// draw over two. The others are Codicons, which VS Code and so the extension use too.
icons! {
    Format "¶" "\u{eb0f}",
    Visual "❖" "\u{ebb9}",
    Diff "⇄" "\u{eafd}",
    Source "◧" "\u{eac4}",
    Tree "├" "\u{eb86}",
    Valid "✓" "\u{eba4}",
    Info "•" "\u{ea74}",
    Warning "▲" "\u{ea6c}",
    Error "✗" "\u{ea87}",
    Added "+" "\u{eadc}",
    Removed "−" "\u{eadf}",
    Modified "~" "\u{eade}",
    Applied "✓" "\u{eab2}",
    Rejected "✗" "\u{ea76}",
    Object "◆" "\u{ea8b}",
    Array "≡" "\u{ea8a}",
    String "“" "\u{eb8d}",
    Number "#" "\u{ea90}",
    Boolean "◐" "\u{ea8f}",
    Null "∅" "\u{eabd}",
    Open "→" "\u{ea94}",
    Paste "▣" "\u{eac0}",
    Copy "⧉" "\u{ebcc}",
    Save "↓" "\u{eb4b}",
    Search "⌕" "\u{ea6d}",
    History "◷" "\u{ea82}",
    Pinned "★" "\u{eba0}",
    Marked "●" "\u{ea71}",
    Folder "▸" "\u{ea83}",
    File "·" "\u{ea7b}",
    Strict "◈" "\u{eb53}",
    Unsaved "●" "\u{ea71}",
    Maximized "□" "\u{eb4c}",
    Move "⇅" "\u{eb22}",
    Mouse "◎" "\u{eba7}",
    Help "?" "\u{eb32}",
    Opened "▾" "\u{eab4}",
    Closed "▸" "\u{eab6}",
}

impl Icon {
    /// The icon with a space after it. Many Nerd Fonts draw over that space too.
    pub fn space(self) -> String {
        match (CURRENT.get(), self) {
            (Icons::Unicode, _) => format!("{} ", self.both()[0]),
            (Icons::Nerd, _) => format!("{} ", self.both()[1]),
            // These are more than decoration: nothing else says the same.
            (
                Icons::None,
                Self::Opened
                | Self::Closed
                | Self::Added
                | Self::Removed
                | Self::Modified
                | Self::Applied
                | Self::Rejected
                | Self::Marked
                | Self::Info
                | Self::Warning
                | Self::Error,
            ) => format!("{} ", self.both()[0]),
            (Icons::None, _) => String::new(),
        }
    }
    /// The icon before some text.
    pub fn with(self, text: &str) -> String {
        self.space() + text
    }
}

/// The ends of a filled label, which a Nerd Font can make round.
pub fn ends() -> Option<[&'static str; 2]> {
    (CURRENT.get() == Icons::Nerd).then_some(["\u{e0b6}", "\u{e0b4}"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::width;

    #[test]
    fn every_icon_is_one_column_wide() {
        for icon in Icon::ALL {
            let [plain, nerd] = icon.both();
            assert_eq!((width(plain), width(nerd)), (1, 1), "{icon:?}");
            let nerd = nerd.chars().next().unwrap();
            // The part of the private use area that is for Codicons.
            assert!(('\u{ea60}'..='\u{ec1e}').contains(&nerd), "{icon:?}");
            // With this behind it, what has a colored variant becomes two columns wide.
            let colored = unicode_width::UnicodeWidthStr::width(&*format!("{plain}\u{fe0f}"));
            assert!(colored == 1 || plain == "#", "{icon:?} can be an emoji");
        }
    }

    #[test]
    fn without_icons_only_the_ones_with_a_meaning_stay() {
        assert_eq!(Icon::Save.with("Save"), "↓ Save");
        choose(Icons::None);
        assert_eq!(Icon::Save.with("Save"), "Save");
        assert_eq!(Icon::Added.space(), "+ ");
        choose(Icons::Nerd);
        assert_eq!(Icon::Save.with("Save"), "\u{eb4b} Save");
        assert!(ends().is_some());
    }
}
