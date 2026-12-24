//! Reading a document and preparing everything the views need from it.

use crate::text::printable;
use jsonbro_core::{
    CoordinateSpace, CoreError, Document, FormatOptions, FormattedDocument, JsString, LineKind,
    ParseOptions, Record, Repair, RepairKind, format, minify, parse_records_utf16, parse_utf16,
};
use serde::de::IgnoredAny;
use std::borrow::Cow;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A repair and where it is.
pub struct PlacedRepair {
    pub repair: Repair,
    /// The formatted line that came from the repaired text.
    pub line: usize,
    /// Position in the source.
    pub offset: usize,
}

/// How to read a document.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    /// One document per line.
    pub lines: bool,
    /// Spaces for each level when showing it.
    pub indent: usize,
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            lines: false,
            indent: FormatOptions::default().indent,
        }
    }
}
impl Reading {
    pub fn format(self) -> FormatOptions {
        FormatOptions {
            indent: self.indent,
            ..FormatOptions::default()
        }
    }
}

/// A document ready to be shown.
pub struct Loaded {
    pub name: String,
    /// The file it came from, if it did.
    pub path: Option<PathBuf>,
    pub formatted: Rc<FormattedDocument>,
    pub repairs: Vec<PlacedRepair>,
    /// What is wrong with the source although no repair says so. The core leaves out some,
    /// such as a trailing comma.
    pub unlisted: Option<String>,
    /// How many records there were, for line-delimited input.
    pub records: Option<usize>,
    /// Bytes it was read from.
    pub bytes: u64,
    /// How many values it has, and containers.
    pub nodes: usize,
    /// The text it was read from.
    pub source: JsString,
    /// Where in the source each formatted line starts, in order.
    pub starts: Vec<u32>,
}

impl Loaded {
    /// Read bytes as one document, or as one document per line.
    ///
    /// Without `how.lines` that is still found out where reading one document would leave
    /// most of the input out.
    pub fn from_bytes(name: &str, bytes: &[u8], how: Reading) -> Result<Self, CoreError> {
        let decoded = String::from_utf8_lossy(bytes);
        let text = decoded.strip_prefix('\u{feff}').unwrap_or(&decoded);
        let mut loaded = Self::read(printable(name), text, bytes.len() as u64, how)?;
        if loaded.repairs.is_empty() {
            loaded.unlisted = match decoded {
                Cow::Owned(_) => Some("not all of it is UTF-8".into()),
                Cow::Borrowed(_) => fault(text, loaded.records.is_some()),
            };
        }
        Ok(loaded)
    }

    fn read(name: String, text: &str, bytes: u64, how: Reading) -> Result<Self, CoreError> {
        let source: Vec<u16> = text.encode_utf16().collect();
        let options = ParseOptions::default();
        if how.lines {
            return Self::from_records(name, source, bytes, None, how);
        }
        let document = parse_utf16(&source, &options)?;
        let cut_short = |repair: &Repair| repair.kind == RepairKind::TrailingContent;
        if document.repairs().iter().any(cut_short) {
            let records = parse_records_utf16(&source, &options)?;
            let whole = |record: &Record| {
                !record.document.structurally_repaired()
                    && matches!(source.get(record.offset), Some(0x5b | 0x7b))
            };
            if records.len() > 1 && records.iter().all(whole) {
                return Self::from_records(name, source, bytes, Some(records), how);
            }
        }
        let formatted = format(&document, &how.format())?;
        Ok(Self {
            name,
            path: None,
            repairs: place_repairs(&document, &formatted)?,
            unlisted: None,
            records: None,
            bytes,
            nodes: document.node_count(),
            starts: starts(&document, &formatted)?,
            source: document.coordinate_text().clone(),
            formatted: Rc::new(formatted),
        })
    }

    /// Read every line that is not blank as a document, and show them as one array.
    ///
    /// Each record is repaired on its own before they are joined, so a broken line cannot
    /// swallow the ones after it.
    fn from_records(
        name: String,
        source: Vec<u16>,
        bytes: u64,
        records: Option<Vec<Record>>,
        how: Reading,
    ) -> Result<Self, CoreError> {
        let options = ParseOptions::default();
        let records = match records {
            Some(records) => records,
            None => parse_records_utf16(&source, &options)?,
        };
        let count = records.len();
        let mut joined = vec![u16::from(b'[')];
        let mut parts = Vec::with_capacity(count);
        for record in records {
            if !parts.is_empty() {
                joined.push(b','.into());
            }
            let compact = minify(&record.document, options.limits.max_input_units)?;
            joined.extend_from_slice(compact.units());
            parts.push(Part::new(record)?);
        }
        joined.push(b']'.into());
        // What this repairs is only a missing comma between the values of one record, or
        // what the record has reported already.
        let document = parse_utf16(&joined, &options)?;
        let formatted = format(&document, &how.format())?;

        let mut starts = vec![0];
        let mut repairs = Vec::new();
        for part in parts {
            let first = starts.len();
            let mut end = first;
            for _ in 0..part.values {
                end = formatted.line(end)?.fold_end.unwrap_or(end) + 1;
            }
            repairs.extend(part.repairs.into_iter().map(|placed| PlacedRepair {
                line: first + placed.line,
                ..placed
            }));
            starts.extend(part.starts);
            // On its own, a record of several values has other lines than here.
            starts.resize(end, *starts.last().unwrap_or(&0));
        }
        // The closing bracket, which an empty array has on its first line.
        starts.resize(formatted.line_count(), source.len() as u32);
        Ok(Self {
            name,
            path: None,
            formatted: Rc::new(formatted),
            repairs,
            unlisted: None,
            records: Some(count),
            bytes,
            nodes: document.node_count(),
            source: JsString::from_units(source),
            starts,
        })
    }

    /// Whether the source was JSON as it is.
    pub fn is_valid(&self) -> bool {
        self.repairs.is_empty() && self.unlisted.is_none()
    }

    /// The name without its extension, for naming files made from it.
    pub fn stem(&self) -> String {
        let name = self.path.as_deref().and_then(Path::file_stem);
        name.map_or("untitled".into(), |name| name.to_string_lossy().into())
    }
}

/// The first thing in a text that is not JSON, and where. Records are several documents.
fn fault(text: &str, records: bool) -> Option<String> {
    // Values are only skipped, so neither depth nor size is a problem.
    let result = match records {
        true => serde_json::Deserializer::from_str(text)
            .into_iter::<IgnoredAny>()
            .try_for_each(|value| value.map(drop)),
        false => serde_json::from_str::<IgnoredAny>(text).map(drop),
    };
    let error = result.err()?;
    let said = error.to_string();
    let what = match said.split(" at line ").next()? {
        // Whatever else has no value or name where one belongs is listed as a repair.
        "expected value" | "key must be a string" => "trailing comma before",
        other => &format!("{other} at"),
    };
    // Repairs count UTF-16 units, and this counts bytes.
    let line = text.split('\n').nth(error.line().saturating_sub(1))?;
    let before = line.get(..error.column().saturating_sub(1));
    let column = before.map_or(error.column(), |before| before.encode_utf16().count() + 1);
    Some(format!("{what} {}:{column}", error.line()))
}

/// What is kept of a record until all are joined.
struct Part {
    /// How many values the record became.
    values: usize,
    repairs: Vec<PlacedRepair>,
    starts: Vec<u32>,
}
impl Part {
    fn new(record: Record) -> Result<Self, CoreError> {
        let document = &record.document;
        let values = document.roots().len();
        let formatted = format(document, &FormatOptions::default())?;
        let mut repairs = place_repairs(document, &formatted)?;
        // Positions in text that had to be unescaped first mean nothing in the source.
        let same_text = document.coordinate_space() == CoordinateSpace::Original;
        for placed in &mut repairs {
            if values > 1 {
                placed.line = 0;
            }
            placed.offset = record.offset + if same_text { placed.offset } else { 0 };
            move_down(&mut placed.repair, record.line - 1);
        }
        let starts = if values > 1 || !same_text {
            vec![record.offset as u32]
        } else {
            let starts = starts(document, &formatted)?.into_iter();
            starts.map(|at| at + record.offset as u32).collect()
        };
        Ok(Self {
            values,
            repairs,
            starts,
        })
    }
}

/// Read a file, or standard input when there is none.
///
/// The input holds one document per line if `how` or the file's extension says so.
pub fn open(file: Option<&Path>, how: Reading) -> Result<Loaded, String> {
    let name = file.map_or("standard input".into(), |file| {
        file.file_name()
            .unwrap_or(file.as_os_str())
            .to_string_lossy()
    });
    let place = file.map_or(name.clone(), |file| file.to_string_lossy());
    let bytes = match file {
        Some(file) => File::open(file).and_then(read_bounded),
        None => read_bounded(io::stdin().lock()),
    }
    .map_err(|error| format!("cannot read {place}: {error}"))?;
    let lines = how.lines || file.is_some_and(is_line_delimited);
    let mut loaded = Loaded::from_bytes(&name, &bytes, Reading { lines, ..how })
        .map_err(|error| format!("cannot open {place}: {error}"))?;
    loaded.path = file.map(|file| std::path::absolute(file).unwrap_or(file.into()));
    Ok(loaded)
}

pub fn is_line_delimited(file: &Path) -> bool {
    let is =
        |name| file.extension().map(OsStr::to_ascii_lowercase) == Some(OsStr::new(name).into());
    is("ndjson") || is("jsonl")
}

/// Read to the end, unless the core is certain to refuse that much.
fn read_bounded(input: impl Read) -> io::Result<Vec<u8>> {
    // No UTF-16 unit takes more than three bytes of UTF-8. Three more for a byte order mark.
    let most = 3 * ParseOptions::default().limits.max_input_units as u64 + 3;
    let mut bytes = Vec::new();
    input.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("larger than {} MB", most / (1024 * 1024)),
        ));
    }
    Ok(bytes)
}

/// Make a repair of one record count lines from the start of the file.
fn move_down(repair: &mut Repair, by: usize) {
    let line = repair.position.line;
    repair.position.line += by;
    if repair.kind == RepairKind::UnclosedContainer {
        // The only message that names a line, which is the one it is reported on.
        repair.message = repair
            .message
            .to_utf8_lossy()
            .replace(
                &format!("on line {line} "),
                &format!("on line {} ", line + by),
            )
            .into();
    }
}

/// Find the formatted line for every repair, in one pass over the lines.
///
/// Lines are in source order, so a repair belongs to the first line that ends after it.
/// Text between two values, such as a name or a missing comma, goes to the later one.
fn place_repairs(
    document: &Document,
    formatted: &FormattedDocument,
) -> Result<Vec<PlacedRepair>, CoreError> {
    let mut repairs: Vec<_> = document.repairs().to_vec();
    repairs.sort_by_key(|repair| repair.offset);
    let last = formatted.line_count() - 1;
    let mut line = 0;
    let mut placed = Vec::with_capacity(repairs.len());
    for repair in repairs {
        while line < last
            && line_end(document, formatted, line)?.is_none_or(|end| end <= repair.offset)
        {
            line += 1;
        }
        // A value that was made up has no place in the source, so the pass stepped over it
        // to the bracket behind it. The repair is about that value or its name.
        let made_up = line > 0
            && formatted.line(line)?.kind == LineKind::Closer
            && line_end(document, formatted, line - 1)?.is_none();
        placed.push(PlacedRepair {
            offset: repair.offset,
            repair,
            line: line - usize::from(made_up),
        });
    }
    Ok(placed)
}

/// Where the source text shown on a line ends. Absent for a value that was made up.
fn line_end(
    document: &Document,
    formatted: &FormattedDocument,
    line: usize,
) -> Result<Option<usize>, CoreError> {
    let entry = formatted.line(line)?;
    let span = document.node(entry.node)?.span();
    Ok(span.map(|span| match entry.kind {
        // Only the bracket is here. What follows it has lines of its own.
        LineKind::Object | LineKind::Array if entry.fold_end.is_some() => span.start + 1,
        // At the end of the input, the innermost open container is the one to show.
        LineKind::Closer => span.end + 1,
        _ => span.end,
    }))
}

/// Where in the source each formatted line starts.
fn starts(document: &Document, formatted: &FormattedDocument) -> Result<Vec<u32>, CoreError> {
    let mut starts = Vec::with_capacity(formatted.line_count());
    let mut last = 0;
    for line in 0..formatted.line_count() {
        let entry = formatted.line(line)?;
        // A value that was made up is where the one before it is.
        if let Some(span) = document.node(entry.node)?.span() {
            last = match entry.kind {
                LineKind::Closer => span.end.saturating_sub(1),
                _ => span.start,
            } as u32;
        }
        starts.push(last);
    }
    Ok(starts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(text: &str) -> Vec<(RepairKind, String)> {
        lines_of(&Loaded::from_bytes("test", text.as_bytes(), Reading::default()).unwrap())
    }
    fn records(text: &str) -> Loaded {
        {
            let lines = Reading {
                lines: true,
                ..Reading::default()
            };
            Loaded::from_bytes("test", text.as_bytes(), lines).unwrap()
        }
    }
    /// Each repair with the line it was placed on.
    fn lines_of(loaded: &Loaded) -> Vec<(RepairKind, String)> {
        let line = |line| String::from_utf16_lossy(loaded.formatted.line_text(line).unwrap());
        loaded
            .repairs
            .iter()
            .map(|placed| (placed.repair.kind, line(placed.line).trim().to_owned()))
            .collect()
    }

    #[test]
    fn only_what_was_json_already_is_valid() {
        let is_valid = |text: &[u8]| {
            let loaded = Loaded::from_bytes("test", text, Reading::default()).unwrap();
            loaded.is_valid()
        };
        let deep = "[".repeat(900) + &"]".repeat(900);
        for text in [
            r#"{"a": [1, 2], "b": {}}"#,
            " \r\n\t[] \n",
            "\u{feff}{}",
            "1e400",
            "[-0, 9007199254740993123]",
            r#"["\ud800", "\u0000", "日本", {"": 1}]"#,
            &deep,
        ] {
            assert!(is_valid(text.as_bytes()), "{text}");
        }
        for text in [
            "[1, 2,]",
            r#"{"a": 1,}"#,
            r#"{"a": [1,], "b": 2}"#,
            "[1] // why",
            "[01]",
            "[.5]",
            "[+1]",
            "[NaN]",
            "[\"a\tb\"]",
            r#"["\x"]"#,
            "['a']",
            "[1",
            "[1] 2",
        ] {
            assert!(!is_valid(text.as_bytes()), "{text}");
        }
        assert!(!is_valid(b"[\"\xff\"]"), "not UTF-8");
    }

    #[test]
    fn every_record_has_to_be_valid() {
        assert!(records("{\"a\": 1}\n\n[2]\r\n3\n").is_valid());
        assert!(records("").is_valid());
        assert!(!records("{\"a\": 1}\n[2,]\n").is_valid());
    }

    #[test]
    fn what_is_wrong_is_said_when_no_repair_does() {
        let unlisted = |text: &str| {
            let loaded = Loaded::from_bytes("test", text.as_bytes(), Reading::default()).unwrap();
            assert!(loaded.repairs.is_empty(), "{text}");
            loaded.unlisted.unwrap()
        };
        assert_eq!(unlisted("[1, 2,]"), "trailing comma before 1:7");
        assert_eq!(unlisted("{\"日本\": 1,\n}"), "trailing comma before 2:1");
        assert_eq!(unlisted("{\"日本\": 1,}"), "trailing comma before 1:10");
        assert_eq!(unlisted("[01]"), "invalid number at 1:3");
        assert_eq!(unlisted(r#"["\x"]"#), "invalid escape at 1:4");
        let lines = records("{\"a\": 1}\n[2,]\n");
        assert_eq!(lines.unlisted.unwrap(), "trailing comma before 2:4");
    }

    #[test]
    fn a_repair_is_placed_on_the_line_it_produced() {
        assert_eq!(
            placed("{\"ok\": 1, name: 'Ada', \"on\": True}"),
            [
                (RepairKind::UnquotedKey, "\"name\": \"Ada\",".into()),
                (RepairKind::SingleQuotes, "\"name\": \"Ada\",".into()),
                (RepairKind::PythonLiteral, "\"on\": true".into()),
            ]
        );
    }

    #[test]
    fn repairs_around_a_made_up_value_are_placed_on_it() {
        assert_eq!(
            placed("{\"ok\": 1, a: }"),
            [
                (RepairKind::UnquotedKey, "\"a\": null".into()),
                (RepairKind::MissingValue, "\"a\": null".into()),
            ]
        );
    }

    #[test]
    fn an_unclosed_container_is_placed_on_the_line_that_opens_it() {
        assert_eq!(
            placed("{\"a\": {\"b\":"),
            [
                (RepairKind::UnclosedContainer, "{".into()),
                (RepairKind::UnclosedContainer, "\"a\": {".into()),
                (RepairKind::MissingValue, "\"b\": null".into()),
            ]
        );
    }

    #[test]
    fn an_empty_document_places_its_repair() {
        assert_eq!(placed(""), [(RepairKind::EmptyDocument, "null".into())]);
    }

    #[test]
    fn a_broken_record_leaves_the_others_alone() {
        let loaded = records("{\"a\": 1}\r\n\n{b: [2\n\"x\n{\"c\": 3}\n");
        assert_eq!(loaded.records, Some(4));
        assert_eq!(
            minify(
                &parse_utf16(loaded.formatted.text().units(), &ParseOptions::default()).unwrap(),
                1000
            )
            .unwrap(),
            r#"[{"a":1},{"b":[2]},"x",{"c":3}]"#.into()
        );
        assert_eq!(
            lines_of(&loaded),
            [
                (RepairKind::UnclosedContainer, "{".into()),
                (RepairKind::UnquotedKey, "\"b\": [".into()),
                (RepairKind::UnclosedContainer, "\"b\": [".into()),
                (RepairKind::UnterminatedString, "\"x\",".into()),
            ]
        );
        // The second record is on the third line of the file, and says so.
        let first = &loaded.repairs[0];
        assert_eq!((first.line, first.repair.position.line), (4, 3));
        assert!(first.repair.message.to_utf8_lossy().contains("on line 3 "));
    }

    #[test]
    fn records_after_one_with_several_values_keep_their_repairs() {
        let loaded = records("{\"a\": 1},{\"b\": 2}\n{c: 3},\n[]\n{d: 4}");
        assert_eq!(loaded.formatted.line(0).unwrap().child_count, 5);
        assert_eq!(
            lines_of(&loaded),
            [
                (RepairKind::UnquotedKey, "\"c\": 3".into()),
                (RepairKind::UnquotedKey, "\"d\": 4".into()),
            ]
        );
    }

    #[test]
    fn a_file_without_records_is_an_empty_array() {
        let loaded = records("\n \n");
        assert_eq!(loaded.records, Some(0));
        assert_eq!(loaded.formatted.text(), &"[]".into());
    }

    #[test]
    fn the_extension_tells_line_delimited_files() {
        for name in ["a.ndjson", "a.b.JSONL"] {
            assert!(is_line_delimited(Path::new(name)), "{name}");
        }
        for name in ["a.json", "jsonl", "ndjson.txt"] {
            assert!(!is_line_delimited(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn lines_are_told_apart_from_a_document_with_something_behind_it() {
        let count = |text: &str| {
            let loaded = Loaded::from_bytes("test", text.as_bytes(), Reading::default()).unwrap();
            loaded.records
        };
        assert_eq!(count("{\"a\": 1}\n{'a': 2}\n"), Some(2));
        assert_eq!(count("[1]\n[2]"), Some(2));
        // One document over several lines, and one followed by something else.
        assert_eq!(count("{\n\"a\": 1\n}"), None);
        assert_eq!(count("{\n\"a\": 1\n}\n{\n\"a\": 2\n}"), None);
        assert_eq!(count("{\"a\": 1} trailing"), None);
        assert_eq!(count("1\n2"), None);
    }

    #[test]
    fn every_line_knows_where_it_came_from() {
        let at = |loaded: &Loaded| -> String {
            let units = loaded.source.units();
            let starts = loaded.starts.iter().map(|&at| units.get(at as usize));
            let text: Vec<u16> = starts.map(|unit| *unit.unwrap_or(&36)).collect();
            assert_eq!(text.len(), loaded.formatted.line_count());
            String::from_utf16(&text).unwrap()
        };
        let one = "  {'k': [7, 'x'], b: true}";
        let loaded = Loaded::from_bytes("test", one.as_bytes(), Reading::default()).unwrap();
        assert_eq!(at(&loaded), "{[7']t}");
        // Two records, one of several values, and the end.
        assert_eq!(at(&records("\n[1]\n{'a': 2}")), "\n[1]{2}$");
        assert_eq!(at(&records("{\"a\":1},{\"b\":2}\n[]")), "{{{{{{{[$");
        assert_eq!(at(&records("")), "$");
    }

    #[test]
    fn repairs_of_a_record_point_into_the_whole_source() {
        let loaded = records("[1]\n{a: 2}");
        let units = loaded.source.units();
        assert_eq!(units[loaded.repairs[0].offset], u16::from(b'a'));
    }
}
