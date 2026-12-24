//! What is asked for on top of the document: files, names and earlier work.

use crate::files;
use crate::history::{History, List};
use crate::text::{Field, printable};
use crossterm::event::{KeyCode, KeyEvent};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Recent files to offer before the folder's own.
const MAX_RECENT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Recent,
    Json,
    Folder,
    Other,
}

pub struct Item {
    pub label: String,
    pub kind: Kind,
    path: PathBuf,
}

/// Choosing a file to open.
pub struct OpenDialog {
    pub field: Field,
    pub items: Vec<Item>,
    pub selected: usize,
    recent: Vec<PathBuf>,
    /// The folder listed last, so that typing does not read it again.
    listed: Option<(PathBuf, Vec<(String, bool)>)>,
}
impl OpenDialog {
    pub fn new(history: &History) -> Self {
        let recent = history.lists.files.iter().map(|file| file.path.clone());
        let mut dialog = Self {
            field: Field::default(),
            items: Vec::new(),
            selected: 0,
            recent: recent.collect(),
            listed: None,
        };
        dialog.refresh();
        dialog
    }

    /// List what the typed text can mean.
    pub fn refresh(&mut self) {
        self.selected = 0;
        self.items.clear();
        let typed = self.field.text.clone();
        let (folder, start) = typed.split_at(typed.rfind('/').map_or(0, |at| at + 1));
        if typed.is_empty() {
            let existing = self.recent.iter().filter(|path| path.is_file());
            self.items
                .extend(existing.take(MAX_RECENT).map(|path| Item {
                    label: files::short(path),
                    kind: Kind::Recent,
                    path: path.clone(),
                }));
        }
        let path = match folder {
            "" => PathBuf::from("."),
            folder => files::expand(folder),
        };
        if self
            .listed
            .as_ref()
            .is_none_or(|(listed, _)| *listed != path)
        {
            self.listed = Some((path.clone(), list(&path)));
        }
        let wanted = start.to_lowercase();
        let names = self.listed.iter().flat_map(|(_, names)| names);
        let mut found: Vec<_> = names
            .filter(|(name, _)| start.starts_with('.') || !name.starts_with('.'))
            .filter_map(|(name, is_folder)| {
                let at = name.to_lowercase().find(&wanted)?;
                let kind = match is_folder {
                    true => Kind::Folder,
                    false if is_json(name) => Kind::Json,
                    false => Kind::Other,
                };
                Some((at > 0, kind, name))
            })
            .collect();
        found.sort();
        // Recent files of this very folder are listed already.
        let recent = |path: &Path| {
            let path = std::path::absolute(path).unwrap_or_default();
            self.items.iter().any(|item| item.path == path)
        };
        found.retain(|(.., name)| !recent(&path.join(name)));
        self.items
            .extend(found.into_iter().map(|(_, kind, name)| Item {
                label: format!("{folder}{name}"),
                kind,
                path: path.join(name),
            }));
    }

    /// Handle a key. Returns a file once one is chosen.
    pub fn key(&mut self, key: KeyEvent) -> Option<PathBuf> {
        let last = self.items.len().saturating_sub(1);
        match key.code {
            KeyCode::Down => self.selected = (self.selected + 1).min(last),
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::PageDown => self.selected = (self.selected + 10).min(last),
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
            KeyCode::Tab | KeyCode::Enter => match self.items.get(self.selected) {
                Some(item) if item.kind == Kind::Folder => {
                    let label = format!("{}/", item.label);
                    self.field.set(label);
                    self.refresh();
                }
                Some(item) if key.code == KeyCode::Tab => {
                    let label = item.label.clone();
                    self.field.set(label);
                    self.refresh();
                }
                Some(item) => return Some(item.path.clone()),
                // It says what is wrong with a file that is not there.
                None if key.code == KeyCode::Enter => return Some(files::expand(&self.field.text)),
                None => {}
            },
            _ => {
                if self.field.key(key) {
                    self.refresh();
                }
            }
        }
        None
    }
}

fn list(folder: &Path) -> Vec<(String, bool)> {
    // A folder that cannot be read has nothing to offer.
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            (printable(&name) == name).then_some((name, entry.path().is_dir()))
        })
        .collect()
}

fn is_json(name: &str) -> bool {
    let name = name.to_lowercase();
    [".json", ".jsonl", ".ndjson", ".geojson", ".jsonc", ".json5"]
        .iter()
        .any(|end| name.ends_with(end))
}

/// Choosing where to save.
pub struct SaveDialog {
    pub field: Field,
    /// The path that turned out to be taken. Saving there again replaces the file.
    pub taken: Option<String>,
}
impl SaveDialog {
    /// Suggest a name in the folder the document came from.
    pub fn new(from: Option<&Path>, name: &str) -> Self {
        let folder = from.and_then(Path::parent);
        let path = folder.map_or(name.into(), |folder| files::short(&folder.join(name)));
        Self {
            field: Field::new(path),
            taken: None,
        }
    }

    pub fn path(&self) -> PathBuf {
        files::expand(self.field.text.trim())
    }

    /// Write the file. Returns false if one is there that may not be replaced yet.
    pub fn save(&mut self, text: &str) -> Result<bool, String> {
        let path = self.path();
        let failed = |error| format!("Cannot save {}: {error}", self.field.text);
        if self.field.text.trim().is_empty() {
            return Err("Type a file name".into());
        }
        if self.taken.as_ref() == Some(&self.field.text) {
            return files::replace(&path, text).map(|()| true).map_err(failed);
        }
        match files::create(&path, text) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && path.is_file() => {
                self.taken = Some(self.field.text.clone());
                Ok(false)
            }
            Err(error) => Err(failed(error)),
        }
    }
}

/// Looking through earlier files, documents and comparisons.
pub struct HistoryDialog {
    pub list: List,
    pub selected: usize,
    /// Marked to be removed together.
    pub marked: BTreeSet<usize>,
    pub renaming: Option<Field>,
    /// Whether clearing the list was asked for once.
    pub clearing: bool,
}
impl HistoryDialog {
    pub const LISTS: [(List, &str); 3] = [
        (List::Files, "Files"),
        (List::Documents, "Documents"),
        (List::Comparisons, "Comparisons"),
    ];

    pub fn new(list: List) -> Self {
        Self {
            list,
            selected: 0,
            marked: BTreeSet::new(),
            renaming: None,
            clearing: false,
        }
    }

    pub fn len(&self, history: &History) -> usize {
        match self.list {
            List::Files => history.lists.files.len(),
            list => history.lists.entries(list).len(),
        }
    }

    /// Go to the next or the previous list.
    pub fn step(&mut self, forward: bool) {
        let lists = Self::LISTS;
        let at = lists.iter().position(|(list, _)| *list == self.list);
        let step = if forward { 1 } else { lists.len() - 1 };
        *self = Self::new(lists[(at.unwrap_or(0) + step) % lists.len()].0);
    }

    /// What an action is about: the marked entries, or else the selected one.
    pub fn chosen(&self) -> Vec<usize> {
        match self.marked.is_empty() {
            true => vec![self.selected],
            false => self.marked.iter().copied().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(dialog: &mut OpenDialog, code: KeyCode) -> Option<PathBuf> {
        dialog.key(KeyEvent::from(code))
    }

    #[test]
    fn files_are_found_by_part_of_their_name() {
        let folder = tempfile::tempdir().unwrap();
        let base = format!("{}/", folder.path().to_str().unwrap());
        fs::create_dir(folder.path().join("data")).unwrap();
        for name in ["b.json", "a.txt", ".hidden.json", "data/api.json"] {
            fs::write(folder.path().join(name), "1").unwrap();
        }
        let mut dialog = OpenDialog::new(&History::default());
        dialog.field.set(base.clone());
        dialog.refresh();
        let labels = |dialog: &OpenDialog| -> Vec<String> {
            let labels = dialog
                .items
                .iter()
                .map(|item| item.label.replace(&base, ""));
            labels.collect()
        };
        assert_eq!(labels(&dialog), ["b.json", "data", "a.txt"]);
        for typed in "AT".chars() {
            press(&mut dialog, KeyCode::Char(typed));
        }
        assert_eq!(labels(&dialog), ["data"]);
        assert_eq!(press(&mut dialog, KeyCode::Enter), None);
        assert_eq!(labels(&dialog), ["data/api.json"]);
        let chosen = press(&mut dialog, KeyCode::Enter);
        assert_eq!(chosen, Some(folder.path().join("data/api.json")));
    }

    #[test]
    fn a_file_is_replaced_only_when_asked_twice() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("a.json");
        let mut dialog = SaveDialog::new(Some(&source), "a.formatted.json");
        assert_eq!(dialog.save("1"), Ok(true));
        let mut dialog = SaveDialog::new(Some(&source), "a.formatted.json");
        assert_eq!(dialog.save("2"), Ok(false));
        // Another name in between asks again.
        let same = dialog.field.text.clone();
        dialog
            .field
            .set(folder.path().join("a").to_str().unwrap().into());
        assert_eq!(dialog.save("3"), Ok(true));
        dialog.field.set(same);
        assert_eq!(dialog.save("2"), Ok(true));
        let text = fs::read_to_string(folder.path().join("a.formatted.json")).unwrap();
        assert_eq!(text, "2");
        dialog.field.set(folder.path().to_str().unwrap().into());
        assert!(dialog.save("4").is_err());
        dialog.field.set(" ".into());
        assert!(dialog.save("5").is_err());
    }
}
