//! What was opened and compared before, with the extension's limits.

use crate::files;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How much to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Entries in each list, not counting pinned ones.
    pub entries: usize,
    /// Bytes of one document.
    pub entry_size: usize,
    /// Bytes of all documents together.
    pub total_size: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: 50,
            entry_size: 128 * 1024,
            total_size: 5 * 1024 * 1024,
        }
    }
}
const MAX_PINNED: usize = 10;
const MAX_FILES: usize = 20;

/// One document of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub name: String,
    pub text: String,
    /// One document per line.
    #[serde(default)]
    pub lines: bool,
    /// Size of the whole document, of which `text` may be only the start.
    pub size: u64,
}
impl Kept {
    /// Keep a document, or the start of one that has more than `most` bytes.
    pub fn new(name: &str, text: &str, lines: bool, most: usize) -> Self {
        Self {
            name: name.into(),
            text: text[..text.floor_char_boundary(most)].into(),
            lines,
            size: text.len() as u64,
        }
    }
    pub fn is_cut(&self) -> bool {
        (self.text.len() as u64) < self.size
    }
}

/// A document, or the two sides of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub documents: Vec<Kept>,
    /// Seconds since 1970.
    pub time: u64,
    #[serde(default)]
    pub pinned: bool,
    /// The name the user gave it.
    #[serde(default)]
    pub title: Option<String>,
}
impl Entry {
    fn bytes(&self) -> usize {
        self.documents.iter().map(|kept| kept.text.len()).sum()
    }
    fn same_text(&self, documents: &[Kept]) -> bool {
        let texts = |documents: &[Kept]| documents.iter().map(|kept| kept.text.clone()).collect();
        let (mine, theirs): (Vec<_>, Vec<_>) = (texts(&self.documents), texts(documents));
        mine == theirs
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: PathBuf,
    pub time: u64,
}

/// Which list an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Files,
    Documents,
    Comparisons,
}

/// Every list has the newest first.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Lists {
    pub files: Vec<RecentFile>,
    pub documents: Vec<Entry>,
    pub comparisons: Vec<Entry>,
}
impl Lists {
    pub fn entries(&self, list: List) -> &[Entry] {
        match list {
            List::Files => &[],
            List::Documents => &self.documents,
            List::Comparisons => &self.comparisons,
        }
    }
    fn entries_mut(&mut self, list: List) -> Option<&mut Vec<Entry>> {
        match list {
            List::Files => None,
            List::Documents => Some(&mut self.documents),
            List::Comparisons => Some(&mut self.comparisons),
        }
    }

    /// Bytes of all documents together.
    pub fn bytes(&self) -> usize {
        let both = self.documents.iter().chain(&self.comparisons);
        both.map(Entry::bytes).sum()
    }

    /// Drop the oldest entries until everything fits. Pinned ones always stay.
    fn trim(&mut self, limits: Limits) {
        for entries in [&mut self.documents, &mut self.comparisons] {
            let mut kept = 0;
            entries.retain(|entry| {
                kept += usize::from(!entry.pinned);
                entry.pinned || kept <= limits.entries
            });
        }
        let mut total = self.bytes();
        while total > limits.total_size {
            // The oldest of a list is its last one.
            let last = |entries: &[Entry]| entries.iter().rposition(|entry| !entry.pinned);
            let (document, comparison) = (last(&self.documents), last(&self.comparisons));
            let removed = match (document, comparison) {
                (Some(a), Some(b)) if self.documents[a].time <= self.comparisons[b].time => {
                    self.documents.remove(a)
                }
                (_, Some(b)) => self.comparisons.remove(b),
                (Some(a), None) => self.documents.remove(a),
                (None, None) => break,
            };
            total -= removed.bytes();
        }
    }
}

/// The lists, and the file they are kept in.
#[derive(Default)]
pub struct History {
    /// Absent when nothing is to be kept after quitting.
    file: Option<PathBuf>,
    pub limits: Limits,
    pub lists: Lists,
}

impl History {
    /// Read the history. A file that is not there yet is an empty one.
    pub fn open(file: PathBuf) -> io::Result<Self> {
        Ok(Self {
            lists: read(&file)?,
            limits: Limits::default(),
            file: Some(file),
        })
    }

    /// Where the history is kept for this user.
    pub fn default_file() -> Option<PathBuf> {
        let folder = files::user_folder("LOCALAPPDATA", "XDG_STATE_HOME", ".local/state")?;
        Some(folder.join("jsonbro/history.json"))
    }

    pub fn add_file(&mut self, path: &Path) -> io::Result<()> {
        // JSON cannot hold a path that is not Unicode.
        if path.to_str().is_none() {
            return Ok(());
        }
        self.refresh()?;
        self.change(|lists| {
            lists.files.retain(|file| file.path != path);
            let time = now();
            let path = path.to_owned();
            lists.files.insert(0, RecentFile { path, time });
            lists.files.truncate(MAX_FILES);
        })
    }

    /// Add a document or a comparison. If it is there already it moves to the top.
    pub fn add(&mut self, documents: Vec<Kept>) -> io::Result<()> {
        let list = match documents.len() {
            1 => List::Documents,
            _ => List::Comparisons,
        };
        self.refresh()?;
        self.change(|lists| {
            let Some(entries) = lists.entries_mut(list) else {
                return;
            };
            let known = entries.iter().position(|entry| entry.same_text(&documents));
            let known = known.map(|at| entries.remove(at));
            entries.insert(
                0,
                Entry {
                    documents,
                    time: now(),
                    pinned: known.as_ref().is_some_and(|entry| entry.pinned),
                    title: known.and_then(|entry| entry.title),
                },
            );
        })
    }

    /// Remove some entries, by position.
    pub fn remove(&mut self, list: List, positions: &[usize]) -> io::Result<()> {
        fn without<T>(items: &mut Vec<T>, positions: &[usize]) {
            let mut at = 0;
            items.retain(|_| {
                at += 1;
                !positions.contains(&(at - 1))
            });
        }
        self.change(|lists| match lists.entries_mut(list) {
            Some(entries) => without(entries, positions),
            None => without(&mut lists.files, positions),
        })
    }

    /// Pin or unpin an entry. Returns false if there are too many already.
    pub fn pin(&mut self, list: List, position: usize) -> io::Result<bool> {
        let mut done = false;
        self.change(|lists| {
            let both = lists.documents.iter().chain(&lists.comparisons);
            let pinned = both.filter(|entry| entry.pinned).count();
            let entry = lists
                .entries_mut(list)
                .and_then(|list| list.get_mut(position));
            if let Some(entry) = entry.filter(|entry| entry.pinned || pinned < MAX_PINNED) {
                entry.pinned = !entry.pinned;
                done = true;
            }
        })?;
        Ok(done)
    }

    pub fn rename(&mut self, list: List, position: usize, title: &str) -> io::Result<()> {
        self.change(|lists| {
            let entry = lists
                .entries_mut(list)
                .and_then(|list| list.get_mut(position));
            if let Some(entry) = entry {
                entry.title = Some(title.trim().to_owned()).filter(|title| !title.is_empty());
            }
        })
    }

    /// Change the lists here and in the file.
    fn change(&mut self, change: impl FnOnce(&mut Lists)) -> io::Result<()> {
        change(&mut self.lists);
        self.lists.trim(self.limits);
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(folder) = file.parent() {
            create_private_folder(folder)?;
        }
        // A new file is readable by this user only, as `replace` makes it.
        files::replace(file, &serde_json::to_string(&self.lists)?)
    }

    /// Read again what another window may have written.
    pub fn refresh(&mut self) -> io::Result<()> {
        if let Some(file) = &self.file {
            self.lists = read(file)?;
        }
        Ok(())
    }
}

fn read(file: &Path) -> io::Result<Lists> {
    match fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Lists::default()),
        Err(error) => Err(error),
    }
}

fn create_private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// How long ago something was.
pub fn ago(time: u64, now: u64) -> String {
    let seconds = now.saturating_sub(time);
    let (count, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "min"),
        3600..86_400 => (seconds / 3600, "h"),
        86_400..604_800 => (seconds / 86_400, "d"),
        _ => (seconds / 604_800, "w"),
    };
    format!("{count} {unit} ago")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_ENTRIES: usize = 50;
    const MAX_ENTRY_SIZE: usize = 128 * 1024;
    const MAX_TOTAL_SIZE: usize = 5 * 1024 * 1024;

    fn document(text: &str) -> Vec<Kept> {
        vec![Kept::new("a", text, false, MAX_ENTRY_SIZE)]
    }

    #[test]
    fn the_same_text_moves_to_the_top_and_keeps_its_title_and_pin() {
        let mut history = History::default();
        history.add(document("1")).unwrap();
        history.rename(List::Documents, 0, " one ").unwrap();
        assert!(history.pin(List::Documents, 0).unwrap());
        history.add(document("2")).unwrap();
        history.add(document("1")).unwrap();
        let entries = history.lists.entries(List::Documents);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title.as_deref(), Some("one"));
        assert!(entries[0].pinned);
    }

    #[test]
    fn a_large_document_is_cut_between_characters() {
        let kept = Kept::new("a", &"é".repeat(MAX_ENTRY_SIZE), false, MAX_ENTRY_SIZE);
        assert!(kept.is_cut());
        assert!(kept.text.len() <= MAX_ENTRY_SIZE);
        assert_eq!(kept.size, 2 * MAX_ENTRY_SIZE as u64);
        assert!(!Kept::new("a", "é", false, 2).is_cut());
    }

    #[test]
    fn the_oldest_go_first_and_pinned_ones_stay() {
        let mut history = History::default();
        history.add(document("pinned")).unwrap();
        history.pin(List::Documents, 0).unwrap();
        for n in 0..MAX_ENTRIES + 5 {
            history.add(document(&n.to_string())).unwrap();
        }
        let entries = &history.lists.documents;
        assert_eq!(entries.len(), MAX_ENTRIES + 1);
        assert_eq!(entries[0].documents[0].text, (MAX_ENTRIES + 4).to_string());
        assert_eq!(entries[MAX_ENTRIES].documents[0].text, "pinned");
    }

    #[test]
    fn everything_together_stays_within_its_size() {
        let mut history = History::default();
        for n in 0..45 {
            history
                .add(document(&format!("{n}{}", "x".repeat(MAX_ENTRY_SIZE))))
                .unwrap();
        }
        let total: usize = history.lists.documents.iter().map(Entry::bytes).sum();
        assert_eq!(total, MAX_TOTAL_SIZE);
        assert!(
            history.lists.documents[0].documents[0]
                .text
                .starts_with("44")
        );
    }

    #[test]
    fn the_limits_can_be_chosen() {
        let mut history = History::default();
        history.limits.entries = 2;
        for n in 0..4 {
            history.add(document(&n.to_string())).unwrap();
        }
        assert_eq!(history.lists.documents.len(), 2);
        history.limits.total_size = 1;
        history.add(document("5")).unwrap();
        assert_eq!(history.lists.documents.len(), 1);
        assert_eq!(history.lists.bytes(), 1);
    }

    #[test]
    fn only_so_many_can_be_pinned() {
        let mut history = History::default();
        for n in 0..=MAX_PINNED {
            history.add(document(&n.to_string())).unwrap();
        }
        for at in 0..MAX_PINNED {
            assert!(history.pin(List::Documents, at).unwrap());
        }
        assert!(!history.pin(List::Documents, MAX_PINNED).unwrap());
        assert!(history.pin(List::Documents, 0).unwrap());
        assert!(!history.lists.documents[0].pinned);
    }

    #[test]
    fn it_is_still_there_next_time_and_private() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("new/history.json");
        let mut history = History::open(file.clone()).unwrap();
        history.add(document("1")).unwrap();
        history
            .add([document("1"), document("2")].concat())
            .unwrap();
        history.add_file(Path::new("/a")).unwrap();
        history.add_file(Path::new("/b")).unwrap();
        history.add_file(Path::new("/a")).unwrap();
        history.remove(List::Files, &[1]).unwrap();
        let again = History::open(file.clone()).unwrap().lists;
        assert_eq!((again.documents.len(), again.comparisons.len()), (1, 1));
        assert_eq!(again.files[0].path, Path::new("/a"));
        assert_eq!(again.files.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_damaged_file_is_reported_and_not_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("history.json");
        fs::write(&file, "{oops").unwrap();
        assert!(History::open(file.clone()).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{oops");
    }

    #[test]
    fn times_are_rounded_down() {
        assert_eq!(ago(100, 90), "just now");
        assert_eq!(ago(0, 59), "just now");
        assert_eq!(ago(0, 3599), "59 min ago");
        assert_eq!(ago(0, 86_400 * 15), "2 w ago");
    }
}
