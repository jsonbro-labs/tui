//! Drawing. Also notes where things are, for the mouse.

use crate::app::{App, Mode, Opened, Overlay, Prompt, Zone, first_on_view};
use crate::dialogs::{HistoryDialog, Kind, OpenDialog, SaveDialog};
use crate::diff::{Comparison, Filter, Pane, State, path_of, summary};
use crate::graph;
use crate::history::{Entry, History, List, ago, now};
use crate::icons::{self, Icon};
use crate::outline::{Outline, Search};
use crate::text::{
    counted, decode, fit_end, fit_start, grouped, name, printable, shown, size, width,
};
use crate::theme;
use jsonbro_core::{
    CoreError, LineKind, LineToken, SearchMatch, SearchOptions, SearchScope, Severity,
};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use std::iter::Peekable;
use std::ops::Range;

/// Narrower than this, panes are put one above the other or left out.
const WIDE: u16 = 100;
/// Most rows for the list of repairs, with its border.
const MAX_REPAIRS: u16 = 10;

/// Columns of the help for keys, and for what they do.
const HELP_KEY: usize = 12;
const HELP_TEXT: usize = 33;

/// Keys that belong together. The mode is the view they are for, if it is only one.
struct Group {
    icon: Icon,
    name: &'static str,
    mode: Option<Mode>,
    keys: &'static [(&'static str, &'static str)],
}

const HELP: &[Group] = &[
    Group {
        icon: Icon::Diff,
        name: "Diff",
        mode: Some(Mode::Diff),
        keys: &[
            ("Tab", "Next pane"),
            ("a x u", "Apply, reject, undo a change"),
            ("A X U", "The same for all that are listed"),
            ("f", "All, added, removed, modified"),
            ("S", "Strict: leave additions out"),
            ("w", "Save the original with changes"),
        ],
    },
    Group {
        icon: Icon::Visual,
        name: "Visual",
        mode: Some(Mode::Visual),
        keys: &[
            ("t", "Tree or graph"),
            ("⇧ arrows", "Move the graph, or drag it"),
            ("s", "Text beside the picture"),
        ],
    },
    Group {
        icon: Icon::Format,
        name: "Format",
        mode: Some(Mode::Format),
        keys: &[
            ("r", "What was repaired"),
            ("s", "Source beside the text"),
            ("< >", "Scroll sideways, 0 for the start"),
        ],
    },
    Group {
        icon: Icon::Open,
        name: "Documents",
        mode: None,
        keys: &[
            ("o", "Open a file"),
            ("p", "Paste, or use your terminal's"),
            ("e", "Edit in your $EDITOR"),
            ("w", "Save to a file"),
            ("y", "Copy a path, value or document"),
            ("d", "Compare this document"),
            ("H", "History"),
            ("^K", "Clear, in Diff only this side"),
        ],
    },
    Group {
        icon: Icon::Move,
        name: "Move and fold",
        mode: None,
        keys: &[
            ("↑ ↓ j k", "Move, with PgUp PgDn ^U ^D"),
            ("← → h l", "Close and step out, open and in"),
            ("g G", "First and last line"),
            ("Space", "Fold or unfold"),
            ("C E", "Fold all, unfold all"),
            ("- +", "One level less, one more"),
        ],
    },
    Group {
        icon: Icon::Search,
        name: "Search",
        mode: None,
        keys: &[
            ("/", "Search as you type"),
            ("n N", "Next and previous match"),
            ("Tab", "Everywhere, keys or values"),
            ("^T ^R", "Match case, regular expression"),
        ],
    },
    Group {
        icon: Icon::Maximized,
        name: "Window",
        mode: None,
        keys: &[
            ("1 2 3", "Format, Visual, Diff"),
            ("z", "Only this pane, or all of them"),
            ("[ ]", "Move the border between panes"),
            ("#", "Line numbers"),
            ("? q", "This help, quit"),
        ],
    },
    Group {
        icon: Icon::Mouse,
        name: "Mouse",
        mode: None,
        keys: &[
            ("click", "Select, and again to fold"),
            ("wheel", "Scroll what is under it"),
            ("drag", "Move the graph"),
        ],
    },
];

pub fn draw(app: &mut App, frame: &mut Frame) {
    app.zones.clear();
    let [header, body, status, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    draw_header(app, frame, header);
    let drawn = match app.mode {
        Mode::Format => draw_format(app, frame, body),
        Mode::Visual => draw_visual(app, frame, body),
        Mode::Diff => draw_diff(app, frame, body),
    };
    if let Err(error) = drawn {
        frame.render_widget(
            Paragraph::new(error.to_string()).fg(theme::get().error),
            body,
        );
    }
    match &app.overlay {
        Some(Overlay::Search(prompt)) => draw_prompt(prompt, &app.options, frame, status),
        _ => draw_status(app, frame, status),
    }
    draw_hints(app, frame, hints);
    if let Some(Overlay::Help(top)) = &mut app.overlay {
        draw_help(app.mode, top, frame);
    }
    match &app.overlay {
        Some(Overlay::Help(_)) => {}
        Some(Overlay::Copy) => draw_copies(app, frame),
        Some(Overlay::Open(dialog, _)) => draw_open(dialog, app, frame),
        Some(Overlay::Save(dialog)) => draw_save(dialog, frame),
        Some(Overlay::History(dialog)) => draw_history(dialog, &app.history, frame),
        Some(Overlay::Search(_)) | None => {}
    }
    theme::finish(frame.buffer_mut());
}

fn draw_header(app: &mut App, frame: &mut Frame, area: Rect) {
    frame.buffer_mut().set_style(area, theme::surface());
    let brand = Style::new().add_modifier(Modifier::BOLD);
    let mut line = Line::from(vec![
        Span::styled(" {json", brand.fg(theme::get().accent)),
        Span::styled("bro} ", brand.fg(theme::get().key)),
        " ".into(),
    ]);
    for (at, (mode, icon, label)) in [
        (Mode::Format, Icon::Format, "Format"),
        (Mode::Visual, Icon::Visual, "Visual"),
        (Mode::Diff, Icon::Diff, "Diff"),
    ]
    .into_iter()
    .enumerate()
    {
        let label = format!("{} {}", at + 1, icon.with(label));
        let start = line.width();
        match mode == app.mode {
            true => line.extend(theme::pill(&label, theme::get().accent)),
            false => line.push_span(format!(" {label} ").dim()),
        }
        let tab = Rect {
            x: area.x + start as u16,
            y: area.y,
            width: (line.width() - start) as u16,
            height: 1,
        };
        app.zones.push((tab.intersection(area), Zone::Mode(mode)));
        line.push_span(" ");
    }
    frame.render_widget(line, area);
    if area.width > 60 {
        let help = Line::from(vec![theme::key_cap("?"), "help ".dim()]);
        frame.render_widget(help.alignment(Alignment::Right), area);
    }
}

// ------------------------------------------------------------------ documents

/// How to draw the text of a document.
struct Look<'a> {
    numbers: bool,
    active: bool,
    search: Option<&'a Search>,
    /// Lines to point out.
    mark: Option<(Range<usize>, Color)>,
}

fn draw_text(
    outline: &mut Outline,
    look: &Look<'_>,
    frame: &mut Frame,
    area: Rect,
) -> Result<(), CoreError> {
    let digits = match look.numbers {
        true => outline.document.line_count().to_string().len() + 1,
        false => 0,
    };
    // The mark, the number, and the fold marker with a space.
    let gutter = 1 + digits + 2;
    outline.follow(
        area.height.into(),
        usize::from(area.width).saturating_sub(gutter),
    );
    let (document, view) = (&outline.document, &mut outline.view);
    view.more_right = false;
    let mut rows = Vec::with_capacity(view.height);
    for line in outline.folds.lines_at(view.top..view.top + view.height) {
        if line == outline.cursor {
            light_row(rows.len(), frame, area);
        }
        let entry = document.line(line)?;
        let folded = entry.fold_end.is_some() && outline.folds.is_collapsed(line);
        let marker = match entry.fold_end {
            None => "  ".into(),
            Some(_) if folded => Icon::Closed.space(),
            Some(_) => Icon::Opened.space(),
        };
        let marked = look
            .mark
            .as_ref()
            .filter(|(lines, _)| lines.contains(&line));
        let mut spans = vec![match marked {
            Some((_, color)) => "▌".fg(*color),
            None if line == outline.cursor && look.active => "▌".fg(theme::get().accent),
            None => " ".into(),
        }];
        let number = match look.numbers {
            true => format!("{:>width$} ", line + 1, width = digits - 1),
            false => String::new(),
        };
        let (number, marker) = (Span::from(number), Span::from(marker));
        spans.extend(match line == outline.cursor {
            true if look.active => [number.bold().fg(theme::get().accent), marker.bold()],
            true => [number.bold(), marker.bold()],
            false => [number.dim(), marker.dim()],
        });
        let (found, current) = look
            .search
            .map_or((&[][..], None), |search| search.on(line));
        let (text, clipped) = visible_text(
            document.line_text(line)?,
            document.line_tokens(line)?.peekable(),
            found,
            current,
            view.left,
            view.width,
        );
        spans.extend(text);
        view.more_right |= clipped;
        if folded && !clipped {
            let (one, many, closer) = match entry.kind {
                LineKind::Object => ("key", "keys", "}"),
                _ => ("item", "items", "]"),
            };
            let count = counted(entry.child_count, one, many);
            spans.push(format!(" {count} {closer}").dim().italic());
        }
        rows.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(rows), area);
    draw_scrollbar(frame, area, view.top, outline.folds.visible_count());
    Ok(())
}

/// Put a band behind the row the cursor is on.
fn light_row(row: usize, frame: &mut Frame, area: Rect) {
    let row = Rect {
        y: area.y.saturating_add(row as u16),
        height: 1,
        ..area
    };
    let row = row.intersection(area);
    frame.buffer_mut().set_style(row, theme::surface());
}

/// Show on the frame around an area which part of all rows is on view.
fn draw_scrollbar(frame: &mut Frame, area: Rect, top: usize, all: usize) {
    let height = usize::from(area.height);
    if all <= height || height == 0 {
        return;
    }
    let size = (height * height / all).max(1);
    // Rounded up, so that it leaves the top as soon as there is something above.
    let last = all - height;
    let start = (top.min(last) * (height - size)).div_ceil(last);
    let buffer = frame.buffer_mut();
    for row in start..start + size {
        if let Some(cell) = buffer.cell_mut((area.right(), area.y + row as u16)) {
            cell.set_symbol("┃");
        }
    }
}

/// The colored part of a line between two columns, and whether the line goes on after it.
///
/// Reads no further than the last column, because one line can hold megabytes.
fn visible_text(
    text: &[u16],
    mut tokens: Peekable<impl Iterator<Item = LineToken>>,
    matches: &[SearchMatch],
    current: Option<usize>,
    left: usize,
    width: usize,
) -> (Vec<Span<'static>>, bool) {
    let mut spans: Vec<Span> = Vec::new();
    let (mut unit, mut column, mut next_match) = (0, 0, 0);
    for character in decode(text) {
        let (glyph, glyph_width) = shown(character);
        if column + glyph_width > left + width {
            return (spans, true);
        }
        while tokens.next_if(|token| token.range.end <= unit).is_some() {}
        while matches
            .get(next_match)
            .is_some_and(|found| found.range.end <= unit)
        {
            next_match += 1;
        }
        if column >= left {
            let is_found = matches
                .get(next_match)
                .is_some_and(|found| found.range.start <= unit);
            let style = if is_found {
                theme::found(current == Some(next_match))
            } else {
                tokens
                    .peek()
                    .filter(|token| token.range.start <= unit)
                    .map_or(Style::new(), |token| theme::token(token.kind))
            };
            match spans.last_mut() {
                Some(span) if span.style == style => span.content.to_mut().push(glyph),
                _ => spans.push(Span::styled(glyph.to_string(), style)),
            }
        } else if column + glyph_width > left {
            // The left edge cuts a wide character in half.
            spans.push(" ".repeat(column + glyph_width - left).into());
        }
        column += glyph_width;
        unit += character.len_utf16();
    }
    (spans, false)
}

/// The title of a document: its name and how long it is.
fn title(opened: &Opened) -> Line<'static> {
    let loaded = &opened.loaded;
    let mut spans = vec![format!(" {} ", Icon::File.with(&loaded.name)).bold()];
    let mut facts = Vec::new();
    if let Some(records) = loaded.records {
        facts.push(counted(records, "record", "records"));
    }
    let lines = loaded.formatted.line_count();
    facts.push(counted(lines, "line", "lines"));
    spans.push(format!("{} ", facts.join(" · ")).dim());
    Line::from(spans)
}

fn draw_format(app: &mut App, frame: &mut Frame, area: Rect) -> Result<(), CoreError> {
    let Some(opened) = &mut app.opened else {
        draw_welcome(frame, area);
        return Ok(());
    };
    let repairs = opened.loaded.repairs.len();
    let height = match opened.repair {
        Some(_) => {
            let most = MAX_REPAIRS.min(area.height / 2);
            (repairs.min(MAX_REPAIRS.into()) as u16 + 2).min(most)
        }
        None => 0,
    };
    let [area, list] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(height)]).areas(area);
    let show_source = app.show_source && !app.maximized;
    let (left, right) = match show_source {
        true => divide(area, area.width >= WIDE, app.split),
        false => (Rect::ZERO, area),
    };
    if show_source {
        let block = theme::pane(heading(Icon::Source, "Source"), false);
        let inner = block.inner(left);
        frame.render_widget(block, left);
        let offset = opened.source_offset();
        let source = opened.loaded.source.units();
        opened.source.draw(source, offset, frame, inner);
        app.zones.push((inner, Zone::Source));
    }
    let is_active = opened.repair.is_none();
    let mut block = theme::pane(title(opened), is_active);
    if repairs > 0 {
        let repairs = counted(repairs, "repair", "repairs");
        let mut badge = badge(Icon::Warning, &repairs, theme::get().warning);
        badge.push_span("r ".dim());
        block = block.title_top(badge.alignment(Alignment::Right));
    }
    let inner = block.inner(right);
    frame.render_widget(block, right);
    let look = Look {
        numbers: app.line_numbers,
        active: is_active,
        search: opened.search.as_ref(),
        mark: None,
    };
    draw_text(&mut opened.text, &look, frame, inner)?;
    app.zones.push((inner, Zone::Text));
    if let Some(selected) = opened.repair {
        let inner = draw_repairs(opened, selected, frame, list);
        app.zones.push((inner, Zone::Repairs));
    }
    Ok(())
}

/// Split in two, side by side or one above the other. The first gets some percent.
fn divide(area: Rect, beside: bool, percent: u16) -> (Rect, Rect) {
    let parts = [Constraint::Fill(percent), Constraint::Fill(100 - percent)];
    let [a, b] = match beside {
        true => Layout::horizontal(parts).areas(area),
        false => Layout::vertical(parts).areas(area),
    };
    (a, b)
}

/// The title of a pane.
fn heading(icon: Icon, name: &str) -> Span<'static> {
    format!(" {} ", icon.with(name)).bold()
}

/// A short remark in the corner of a pane.
fn badge(icon: Icon, text: &str, color: Color) -> Line<'static> {
    Line::from(format!(" {} ", icon.with(text)).fg(color))
}

/// The name, for the start.
const LOGO: [(&str, &str); 3] = [
    (" ╦╔═╗╔═╗╔╗╔", "╔╗ ╦═╗╔═╗"),
    (" ║╚═╗║ ║║║║", "╠╩╗╠╦╝║ ║"),
    ("╚╝╚═╝╚═╝╝╚╝", "╚═╝╩╚═╚═╝"),
];

fn draw_welcome(frame: &mut Frame, area: Rect) {
    let block = theme::pane("", false);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let key = |key: &'static str, icon: Icon, what: &'static str| {
        let what = icon.with(what);
        let space = " ".repeat(28_usize.saturating_sub(width(&what)));
        Line::from(vec![
            theme::key_cap(key),
            "  ".into(),
            what.into(),
            space.into(),
        ])
    };
    let mut lines = Vec::new();
    if inner.height >= 17 {
        lines.extend(LOGO.map(|(json, bro)| {
            let (json, bro) = (json.fg(theme::get().accent), bro.fg(theme::get().key));
            Line::from(vec![json.bold(), bro.bold()])
        }));
        lines.push(Line::from("Format it. Picture it. Compare it.".dim()));
        lines.push(Line::default());
    }
    lines.extend([
        Line::from("Paste JSON here".bold()),
        Line::from("It does not have to be valid.".dim()),
        Line::default(),
        key("o", Icon::Open, "Open a file"),
        key("p", Icon::Paste, "Paste from the clipboard"),
        key("H", Icon::History, "History"),
        key("3", Icon::Diff, "Compare two documents"),
        key("?", Icon::Help, "All keys"),
    ]);
    let area = inner.centered_vertically(Constraint::Length(lines.len() as u16));
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn draw_repairs(opened: &Opened, selected: usize, frame: &mut Frame, area: Rect) -> Rect {
    let block = theme::pane(heading(Icon::Warning, "Repairs"), true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let repairs = &opened.loaded.repairs;
    // Only what is on view is built: a document can need very many repairs.
    let first = first_on_view(selected, inner.height.into());
    let on_view = repairs.iter().skip(first).take(inner.height.into());
    let rows = on_view.map(|placed| {
        let repair = &placed.repair;
        let position = format!("{}:{}", repair.position.line, repair.position.column);
        let (icon, color) = match repair.severity {
            Severity::Info => (Icon::Info, theme::get().accent),
            Severity::Warning => (Icon::Warning, theme::get().warning),
            Severity::Error => (Icon::Error, theme::get().error),
        };
        let mark = format!(" {}", icon.space()).fg(color);
        let message = printable(&repair.message.to_utf8_lossy());
        Line::from(vec![mark, format!("{position:>8}  ").dim(), message.into()])
    });
    draw_rows(rows.collect(), selected - first, true, frame, inner);
    draw_scrollbar(frame, inner, first, repairs.len());
    inner
}

/// Draw the rows of a list that are on view, with the selected one lit across all of it.
fn draw_rows(rows: Vec<Line<'_>>, selected: usize, active: bool, frame: &mut Frame, area: Rect) {
    frame.render_widget(Paragraph::new(rows), area);
    let row = Rect {
        y: area.y.saturating_add(selected as u16),
        height: 1,
        ..area
    };
    let row = row.intersection(area);
    frame.buffer_mut().set_style(row, theme::selected(active));
}

// --------------------------------------------------------------------- visual

fn draw_visual(app: &mut App, frame: &mut Frame, area: Rect) -> Result<(), CoreError> {
    let Some(opened) = &mut app.opened else {
        draw_welcome(frame, area);
        return Ok(());
    };
    // The graph needs all the room it can get, and the tree only some.
    let beside = app.show_text && !app.maximized && area.width >= WIDE;
    let share = if app.graph {
        app.split * 3 / 5
    } else {
        app.split
    };
    let (picture, text) = match beside {
        true => divide(area, true, 100 - share),
        false => (area, Rect::ZERO),
    };
    let shape = |on: bool, icon: Icon, name: &str| match on {
        true => heading(icon, name).fg(theme::get().accent),
        false => format!(" {} ", icon.with(name)).dim(),
    };
    let shapes = Line::from(vec![
        shape(!app.graph, Icon::Tree, "Tree"),
        "·".dim(),
        shape(app.graph, Icon::Visual, "Graph"),
        "t ".dim(),
    ]);
    let block = theme::pane(title(opened), true).title_top(shapes.alignment(Alignment::Right));
    let inner = block.inner(picture);
    frame.render_widget(block, picture);
    let search = opened.search.as_ref();
    if app.graph {
        let buffer = frame.buffer_mut();
        opened
            .canvas
            .draw(&mut opened.tree, search, buffer, inner)?;
        app.zones.push((inner, Zone::Graph));
    } else {
        draw_tree(&mut opened.tree, search, frame, inner)?;
        app.zones.push((inner, Zone::Tree));
    }
    if beside {
        let block = theme::pane(heading(Icon::Format, "Formatted"), false);
        let inner = block.inner(text);
        frame.render_widget(block, text);
        let selected = opened.text.lines_of(opened.tree.cursor)?;
        let look = Look {
            numbers: app.line_numbers,
            active: false,
            search,
            mark: Some((selected, theme::get().accent)),
        };
        draw_text(&mut opened.text, &look, frame, inner)?;
        app.zones.push((inner, Zone::Text));
    }
    Ok(())
}

fn draw_tree(
    outline: &mut Outline,
    search: Option<&Search>,
    frame: &mut Frame,
    area: Rect,
) -> Result<(), CoreError> {
    outline.follow(area.height.into(), area.width.into());
    let view = &mut outline.view;
    let room = view.left + view.width;
    view.more_right = false;
    let mut rows = Vec::with_capacity(view.height);
    for line in outline.folds.lines_at(view.top..view.top + view.height) {
        let node = outline.document.tree_node(line)?;
        let mark = match node.expandable {
            false => "  ".into(),
            true if outline.folds.is_collapsed(line) => Icon::Closed.space(),
            true => Icon::Opened.space(),
        };
        let kind = theme::kind(node.node_type);
        let label = match (&node.key, node.index) {
            (Some(key), _) => name(key),
            (None, Some(index)) => index.to_string(),
            (None, None) => "$".into(),
        };
        let is_selected = line == outline.cursor;
        if is_selected {
            light_row(rows.len(), frame, area);
        }
        let indent = "│ ".repeat(node.depth.min(room));
        let used = 1 + width(&indent) + 2 + kind.width();
        let label = fit_start(label.chars(), room.saturating_sub(used));
        let left = room.saturating_sub(used + width(&label) + 2);
        let value = match node.value {
            Some(value) => fit_start(decode(value), left),
            None => graph::count(node.node_type, node.child_count, false),
        };
        view.more_right |= value.ends_with('…') || left == 0;
        let found = search.map(|search| search.styles(&outline.document, line));
        let [label_found, value_found] = found.unwrap_or_default();
        let label_style = match label_found {
            Some(style) => style,
            _ if is_selected => theme::selected(true),
            _ if node.key.is_some() => theme::key(),
            _ => theme::dim(),
        };
        rows.push(Line::from(vec![
            match is_selected {
                true => "▌".fg(theme::get().accent),
                false => " ".into(),
            },
            indent.dim(),
            if is_selected { mark.bold() } else { mark.dim() },
            kind,
            Span::styled(label, label_style),
            "  ".into(),
            Span::styled(value, value_found.unwrap_or(theme::value(node.node_type))),
        ]));
    }
    let left = view.left.min(u16::MAX.into()) as u16;
    frame.render_widget(Paragraph::new(rows).scroll((0, left)), area);
    draw_scrollbar(frame, area, view.top, outline.folds.visible_count());
    Ok(())
}

// ----------------------------------------------------------------------- diff

fn draw_diff(app: &mut App, frame: &mut Frame, area: Rect) -> Result<(), CoreError> {
    let (original, changes, modified);
    // The documents get somewhat more than the list between them.
    let share = (app.split + 10).min(80);
    if app.maximized {
        let only = |pane: Pane| match pane == app.diff.pane {
            true => area,
            false => Rect::ZERO,
        };
        original = only(Pane::Original);
        changes = only(Pane::Changes);
        modified = only(Pane::Modified);
    } else if area.width >= WIDE + 20 {
        let columns = [share, 2 * (100 - share), share].map(Constraint::Fill);
        [original, changes, modified] = Layout::horizontal(columns).areas(area);
    } else {
        let sides;
        (changes, sides) = divide(area, false, 100 - share);
        (original, modified) = divide(sides, true, 50);
    }
    let color = app.diff.current().map(|now| theme::change(&now.change).1);
    for (area, pane) in [(original, Pane::Original), (modified, Pane::Modified)] {
        if area.is_empty() {
            continue;
        }
        let is_original = pane == Pane::Original;
        let (label, side, mark) = match is_original {
            true => ("Original", &mut app.diff.original, &app.diff.marks[0]),
            false => ("Modified", &mut app.diff.modified, &app.diff.marks[1]),
        };
        let is_active = app.diff.pane == pane;
        let mut line = Line::from(heading(Icon::File, label));
        if let Some(side) = side {
            line.push_span(format!("{} ", side.loaded.name).dim());
        }
        let mut block = theme::pane(line, is_active);
        if is_original && app.diff.unsaved {
            let mut badge = badge(Icon::Unsaved, "unsaved", theme::get().warning);
            badge.push_span("w ".dim());
            block = block.title_top(badge.alignment(Alignment::Right));
        } else if let Some(side) = side
            && !side.loaded.repairs.is_empty()
        {
            let repairs = counted(side.loaded.repairs.len(), "repair", "repairs");
            let badge = badge(Icon::Warning, &repairs, theme::get().warning);
            block = block.title_top(badge.alignment(Alignment::Right));
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);
        app.zones.push((inner, Zone::Side(pane)));
        match side {
            Some(side) => {
                let look = Look {
                    numbers: app.line_numbers,
                    active: is_active,
                    search: None,
                    mark: mark.clone().zip(color),
                };
                draw_text(&mut side.outline, &look, frame, inner)?;
            }
            None => draw_empty_side(is_active, frame, inner),
        }
    }
    if !changes.is_empty() {
        let inner = draw_changes(&app.diff, frame, changes);
        app.zones.push((inner, Zone::Changes));
    }
    Ok(())
}

fn draw_empty_side(is_active: bool, frame: &mut Frame, area: Rect) {
    let lines = match is_active {
        true => vec![
            Line::from("Paste JSON here".bold()),
            Line::from("or press o to open a file".dim()),
        ],
        false => vec![Line::from("Empty".dim()), Line::from("Tab goes here".dim())],
    };
    let area = area.centered_vertically(Constraint::Length(lines.len() as u16));
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn draw_changes(diff: &Comparison, frame: &mut Frame, area: Rect) -> Rect {
    let is_active = diff.pane == Pane::Changes;
    let mut block = theme::pane(heading(Icon::Diff, "Changes"), is_active);
    if diff.strict {
        let badge = badge(Icon::Strict, "strict", theme::get().warning);
        block = block.title_top(badge.alignment(Alignment::Right));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if diff.changes.is_empty() {
        let lines = match diff.is_ready() {
            true => vec![
                Line::from(
                    Icon::Valid
                        .with("No differences")
                        .bold()
                        .fg(theme::get().success),
                ),
                Line::from("The order of keys does not count.".dim()),
            ],
            false => vec![Line::from("Two documents are needed to compare.".dim())],
        };
        let area = inner.centered_vertically(Constraint::Length(lines.len() as u16));
        frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
        return inner;
    }
    let [filters, list] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
    let mut chips = vec![" ".into()];
    for (filter, name, color) in [
        (Filter::All, "All ".into(), Color::Reset),
        (Filter::Added, Icon::Added.space(), theme::get().added),
        (Filter::Removed, Icon::Removed.space(), theme::get().removed),
        (
            Filter::Modified,
            Icon::Modified.space(),
            theme::get().modified,
        ),
    ] {
        let chip = format!("{name}{}", grouped(diff.count(filter)));
        match filter == diff.filter {
            true => chips.extend(theme::pill(&chip, color)),
            false => chips.push(format!(" {chip} ").fg(color)),
        }
        chips.push(" ".into());
    }
    frame.render_widget(Line::from(chips), filters);

    let height = usize::from(list.height);
    let first = first_on_view(diff.selected, height);
    let room = usize::from(list.width).saturating_sub(5);
    let mut rows = Vec::with_capacity(height);
    for &at in diff.listed.iter().skip(first).take(height) {
        let operation = &diff.changes[at];
        let (sign, color) = theme::change(&operation.change);
        let state = match diff.states[at] {
            State::Pending => "  ".into(),
            State::Applied => Icon::Applied.space().fg(theme::get().success),
            State::Rejected => Icon::Rejected.space().fg(theme::get().error),
        };
        // The path gets what the values leave, and at least half of the row.
        let values = summary(&operation.change, room);
        let left = room.saturating_sub(width(&values) + 2);
        let path = fit_end(&path_of(operation), left.max(room / 2));
        let left = room.saturating_sub(width(&path) + 2);
        let values = summary(&operation.change, left);
        let is_done = diff.states[at] != State::Pending;
        rows.push(Line::from(vec![
            " ".into(),
            state,
            sign.space().bold().fg(color),
            if is_done { path.dim() } else { path.into() },
            "  ".into(),
            values.dim(),
        ]));
    }
    draw_rows(rows, diff.selected - first, is_active, frame, list);
    draw_scrollbar(frame, list, first, diff.listed.len());
    list
}

// --------------------------------------------------------------- bottom lines

/// Whether the document is fine, or how much differs.
fn draw_verdict(app: &App) -> Vec<Span<'static>> {
    let colors = theme::get();
    let (icon, text, color) = match (app.mode, &app.opened) {
        (Mode::Diff, _) if !app.diff.is_ready() => return Vec::new(),
        (Mode::Diff, _) if app.diff.changes.is_empty() => {
            (Icon::Valid, "No differences".into(), colors.success)
        }
        (Mode::Diff, _) => {
            let count = app.diff.changes.len();
            let text = counted(count, "difference", "differences");
            (Icon::Diff, text, colors.accent)
        }
        (_, None) => return Vec::new(),
        (_, Some(opened)) => match opened.loaded.repairs.is_empty() {
            true => (Icon::Valid, "Valid JSON".into(), colors.success),
            false => (Icon::Warning, "Repaired".into(), colors.warning),
        },
    };
    theme::pill(&icon.with(&text), color)
}

fn draw_status(app: &App, frame: &mut Frame, area: Rect) {
    frame.buffer_mut().set_style(area, theme::surface());
    if let Some(message) = &app.message {
        // It may need the whole line, and what it covers is still there after the next key.
        let (icon, color) = match message.is_error {
            true => (Icon::Error, theme::get().error),
            false => (Icon::Applied, theme::get().success),
        };
        let text = icon.with(&message.text);
        let text = fit_start(text.chars(), usize::from(area.width).saturating_sub(2));
        frame.render_widget(Line::from(vec![" ".into(), text.fg(color)]), area);
        return;
    }
    let mut right = Vec::new();
    let mut left = String::new();
    if app.maximized {
        right.push(format!("{}one pane, z for all", Icon::Maximized.space()));
    }
    match (app.mode, &app.opened) {
        (Mode::Diff, _) => {
            let diff = &app.diff;
            if let Some(change) = diff.current() {
                left = path_of(change);
                right.push(format!(
                    "change {}/{}",
                    grouped(diff.selected + 1),
                    grouped(diff.listed.len())
                ));
            }
            if diff.applied() > 0 {
                right.push(format!("{} applied", grouped(diff.applied())));
            }
        }
        (mode, Some(opened)) => {
            let outline = match mode {
                Mode::Visual => &opened.tree,
                _ => &opened.text,
            };
            left = outline.path();
            if let Some(repair) = opened.repair {
                let count = opened.loaded.repairs.len();
                right.push(format!("repair {}/{}", repair + 1, grouped(count)));
            } else if let Some(search) = &opened.search {
                let more = if search.truncated { "+" } else { "" };
                let count = grouped(search.matches.len());
                right.push(format!(
                    "match {}/{count}{more}",
                    grouped(search.current + 1)
                ));
            }
            let (nodes, truncated) = opened.canvas.drawn();
            if mode == Mode::Visual && app.graph && truncated {
                right.push(format!("only {} drawn, fold some", grouped(nodes)));
            }
            right.push(format!("line {}", grouped(outline.cursor + 1)));
            right.push(match mode {
                Mode::Visual => counted(opened.loaded.nodes, "node", "nodes"),
                _ => size(opened.loaded.bytes),
            });
        }
        _ => {}
    }
    let right = format!(" {} ", right.join(" · "));
    let verdict = Line::from(draw_verdict(app));
    let widths = [
        Constraint::Length(verdict.width() as u16),
        Constraint::Min(0),
        Constraint::Length(width(&right) as u16),
    ];
    let [verdict_area, left_area, right_area] = Layout::horizontal(widths).areas(area);
    frame.render_widget(verdict, verdict_area);
    let path = fit_end(&left, usize::from(left_area.width).saturating_sub(2));
    frame.render_widget(Line::from(vec![" ".into(), path.bold()]), left_area);
    frame.render_widget(Line::from(right.dim()), right_area);
}

/// The keys that matter most right now.
fn draw_hints(app: &App, frame: &mut Frame, area: Rect) {
    let keys: &[(&str, &str)] = match (&app.overlay, app.mode) {
        (Some(Overlay::Search(_)), _) => &[
            ("⏎", "done"),
            ("Esc", "cancel"),
            ("Tab", "keys or values"),
            ("^T", "match case"),
            ("^R", "regular expression"),
        ],
        (Some(Overlay::Open(..)), _) => &[("⏎", "open"), ("Tab", "complete"), ("Esc", "cancel")],
        (Some(Overlay::Save(_)), _) => &[("⏎", "save"), ("Esc", "cancel")],
        (Some(Overlay::History(dialog)), _) if dialog.renaming.is_some() => {
            &[("⏎", "rename"), ("Esc", "cancel")]
        }
        (Some(Overlay::History(dialog)), _) if dialog.list == List::Files => &[
            ("⏎", "open"),
            ("Tab", "next list"),
            ("Space", "mark"),
            ("x", "remove"),
            ("X", "clear"),
            ("Esc", "close"),
        ],
        (Some(Overlay::History(_)), _) => &[
            ("⏎", "open"),
            ("Tab", "next list"),
            ("p", "pin"),
            ("r", "rename"),
            ("Space", "mark"),
            ("x", "remove"),
            ("X", "clear"),
            ("Esc", "close"),
        ],
        (Some(Overlay::Copy), _) => &[("Esc", "close")],
        (Some(Overlay::Help(_)), _) => &[("↑↓", "scroll"), ("Esc", "close")],
        (None, Mode::Format | Mode::Visual) if app.opened.is_none() => &[
            ("o", "open"),
            ("p", "paste"),
            ("H", "history"),
            ("?", "help"),
            ("q", "quit"),
        ],
        (None, Mode::Format) if app.opened.as_ref().is_some_and(|it| it.repair.is_some()) => &[
            ("↑↓", "move"),
            ("s", "source"),
            ("⏎", "go there"),
            ("Esc", "close"),
        ],
        (None, Mode::Format) => &[
            ("/", "search"),
            ("Space", "fold"),
            ("C E", "all"),
            ("r", "repairs"),
            ("s", "source"),
            ("y", "copy"),
            ("w", "save"),
            ("e", "edit"),
            ("d", "compare"),
            ("o", "open"),
        ],
        (None, Mode::Visual) => &[
            ("t", "tree or graph"),
            ("←→", "out, in"),
            ("Space", "fold"),
            ("- +", "levels"),
            ("/", "search"),
            ("y", "copy"),
            ("s", "text"),
        ],
        (None, Mode::Diff) if app.diff.pane != Pane::Changes => &[
            ("Tab", "next pane"),
            ("o", "open"),
            ("e", "edit"),
            ("Space", "fold"),
            ("w", "save original"),
        ],
        (None, Mode::Diff) if app.diff.is_ready() => &[
            ("a", "apply"),
            ("x", "reject"),
            ("u", "undo"),
            ("A X U", "all"),
            ("f", "filter"),
            ("S", "strict"),
            ("w", "save original"),
            ("y", "copy"),
            ("Tab", "next pane"),
        ],
        (None, Mode::Diff) => &[("o", "open"), ("p", "paste"), ("Tab", "next pane")],
    };
    let mut spans = Vec::new();
    let mut used = 0;
    for (key, what) in keys {
        let length = width(key) + width(what) + 5;
        if used + length > usize::from(area.width) {
            break;
        }
        used += length;
        spans.push(theme::key_cap(key));
        spans.push(format!(" {what}  ").dim());
    }
    frame.render_widget(Line::from(spans), area);
}

fn draw_prompt(prompt: &Prompt, options: &SearchOptions, frame: &mut Frame, area: Rect) {
    frame.buffer_mut().set_style(area, theme::surface());
    let on = |on: bool, name: &str| match on {
        true => theme::pill(name, theme::get().accent),
        false => vec![format!(" {name} ").dim()],
    };
    let scope = match options.scope {
        SearchScope::All => " everywhere ",
        SearchScope::Keys => " keys ",
        SearchScope::Values => " values ",
    };
    let mut right = Vec::new();
    if let Some(error) = &prompt.error {
        right.push(format!("{} ", printable(error)).fg(theme::get().error));
    }
    right.push(scope.bold());
    right.extend(on(options.match_case, "case"));
    right.extend(on(options.regex, "regex"));
    let right = Line::from(right);
    let widths = [
        Constraint::Min(12),
        Constraint::Length(right.width() as u16),
    ];
    let [left_area, right_area] = Layout::horizontal(widths).areas(area);
    let mark = format!(" {}", Icon::Search.space());
    let mark = if mark == " " { " / ".into() } else { mark };
    let used = width(&mark);
    let mark = mark.bold().fg(theme::get().accent);
    let room = usize::from(left_area.width).saturating_sub(used + 1);
    let (text, cursor) = prompt.field.view(room);
    frame.render_widget(Line::from(vec![mark, text.into()]), left_area);
    frame.set_cursor_position((left_area.x + (used + cursor) as u16, left_area.y));
    frame.render_widget(right, right_area);
}

// ------------------------------------------------------------------- overlays

/// Clear a place in the middle and draw a frame there. Returns what is inside.
fn popup(frame: &mut Frame, icon: Icon, title: &str, width: u16, height: u16) -> Rect {
    // What is behind steps back.
    let everything = frame.area();
    let behind = Rect {
        height: everything.height.saturating_sub(1),
        ..everything
    };
    let faint = theme::dim().remove_modifier(Modifier::BOLD | Modifier::REVERSED);
    let faint = faint.fg(Color::Reset).bg(Color::Reset);
    let buffer = frame.buffer_mut();
    buffer.set_style(behind, faint);
    // The round ends of labels that are no longer filled.
    for cell in &mut buffer.content {
        if icons::ends().is_some_and(|ends| ends.contains(&cell.symbol())) {
            cell.set_symbol(" ");
        }
    }
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    let block = theme::pane(heading(icon, title), true);
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    inner
}

fn draw_help(mode: Mode, top: &mut usize, frame: &mut Frame) {
    let (accent, room) = (theme::get().accent, HELP_KEY + HELP_TEXT);
    let block = |group: &Group| {
        let is_here = group.mode == Some(mode);
        let title = group.icon.with(group.name);
        let note = if is_here { " this view " } else { "" };
        let rule = room.saturating_sub(width(&title) + width(note) + 2);
        let mut lines = vec![Line::from(vec![
            format!(" {title} ").bold().fg(accent),
            note.bold(),
            "─".repeat(rule).dim(),
        ])];
        lines.extend(group.keys.iter().map(|(key, what)| {
            let cap = theme::key_cap(key);
            let space = HELP_KEY.saturating_sub(cap.width() + 1);
            Line::from(vec![
                " ".into(),
                cap,
                " ".repeat(space).into(),
                (*what).into(),
            ])
        }));
        lines.push(Line::default());
        lines
    };
    // The keys of the view that is open come first.
    let mut groups: Vec<_> = HELP.iter().collect();
    groups.sort_by_key(|group| group.mode != Some(mode));
    let area = frame.area();
    let count = if usize::from(area.width) >= 2 * room + 6 {
        2
    } else {
        1
    };
    let mut columns: Vec<Vec<Line>> = vec![Vec::new(); count];
    for group in groups {
        // Fill the shorter one.
        if let Some(column) = columns.iter_mut().min_by_key(|column| column.len()) {
            column.extend(block(group));
        }
    }
    let rows = columns.iter().map(Vec::len).max().unwrap_or(0);
    let height = (rows as u16 + 4).min(area.height.saturating_sub(2));
    let inner = popup(
        frame,
        Icon::Help,
        "Keys",
        (count * (room + 2)) as u16 + 2,
        height,
    );
    let [_, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    *top = (*top).min(rows.saturating_sub(list.height.into()));
    let parts = Layout::horizontal(vec![Constraint::Fill(1); count]).split(list);
    for (column, area) in columns.into_iter().zip(parts.iter()) {
        frame.render_widget(Paragraph::new(column).scroll((*top as u16, 0)), *area);
    }
    draw_scrollbar(frame, list, *top, rows);
    let version = concat!(" jsonbro ", env!("CARGO_PKG_VERSION"));
    let settings = "jsonbro --init-config writes a settings file ";
    let line = Line::from(vec![version.bold(), " · ".dim(), settings.dim()]);
    frame.render_widget(line, foot);
}

fn draw_copies(app: &App, frame: &mut Frame) {
    let copies = app.copies();
    let inner = popup(frame, Icon::Copy, "Copy", 38, copies.len() as u16 + 2);
    let lines = copies.into_iter().map(|(key, what)| {
        let key = theme::key_cap(&key.to_string());
        Line::from(vec![" ".into(), key, "  ".into(), what.into()])
    });
    frame.render_widget(Paragraph::new(lines.collect::<Vec<_>>()), inner);
}

/// Draw a field on the first row and return what is left below it.
fn draw_field(field: &crate::text::Field, label: &str, frame: &mut Frame, area: Rect) -> Rect {
    let [row, rest] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let used = width(label) + 2;
    let (text, cursor) = field.view(usize::from(row.width).saturating_sub(used + 1));
    let line = Line::from(vec![
        format!(" {label} ").bold().fg(theme::get().accent),
        text.into(),
    ]);
    frame.render_widget(line, row);
    frame.set_cursor_position((row.x + (used + cursor) as u16, row.y));
    rest
}

fn draw_open(dialog: &OpenDialog, app: &App, frame: &mut Frame) {
    let title = match &app.overlay {
        Some(Overlay::Open(_, crate::app::Target::Original)) => "Open the original",
        Some(Overlay::Open(_, crate::app::Target::Modified)) => "Open the modified document",
        _ => "Open",
    };
    let height = frame.area().height.saturating_sub(4).clamp(6, 20);
    let inner = popup(frame, Icon::Open, title, 72, height);
    let list = draw_field(&dialog.field, "›", frame, inner);
    let list = Rect {
        y: list.y + 1,
        height: list.height.saturating_sub(1),
        ..list
    };
    if dialog.items.is_empty() {
        let text = "  Nothing here matches".dim();
        return frame.render_widget(Line::from(text), list);
    }
    let rows = list.height.into();
    let first = first_on_view(dialog.selected, rows);
    let room = usize::from(list.width).saturating_sub(12);
    let on_view = dialog.items.iter().skip(first).take(rows);
    let lines = on_view.map(|item| {
        let accent = theme::get().accent;
        let (icon, kind) = match item.kind {
            Kind::Recent => (Icon::History.space().fg(accent), "recent"),
            Kind::Json => (Icon::Format.space().fg(theme::get().string), ""),
            Kind::Folder => (Icon::Folder.space().fg(accent), ""),
            Kind::Other => (Icon::File.space().dim(), ""),
        };
        // One more, to keep the name apart from what follows it.
        let room = room.saturating_sub(icon.width() + 1);
        let label = fit_end(&printable(&item.label), room);
        let space = " ".repeat(room.saturating_sub(width(&label)));
        let label = match item.kind {
            Kind::Folder => format!("{label}/").fg(accent),
            Kind::Other => label.dim(),
            Kind::Recent | Kind::Json => label.into(),
        };
        Line::from(vec![
            "  ".into(),
            icon,
            label,
            space.into(),
            " ".into(),
            kind.dim(),
        ])
    });
    draw_rows(lines.collect(), dialog.selected - first, true, frame, list);
    draw_scrollbar(frame, list, first, dialog.items.len());
}

fn draw_save(dialog: &SaveDialog, frame: &mut Frame) {
    let inner = popup(frame, Icon::Save, "Save as", 72, 3);
    draw_field(&dialog.field, "›", frame, inner);
}

fn draw_history(dialog: &HistoryDialog, history: &History, frame: &mut Frame) {
    let height = frame.area().height.saturating_sub(4).clamp(6, 24);
    let inner = popup(frame, Icon::History, "History", 90, height);
    let [tabs, _, mut list] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(inner);
    let mut spans = vec![" ".into()];
    for (kind, label) in HistoryDialog::LISTS {
        let (icon, count) = match kind {
            List::Files => (Icon::File, history.lists.files.len()),
            List::Documents => (Icon::Format, history.lists.documents.len()),
            List::Comparisons => (Icon::Diff, history.lists.comparisons.len()),
        };
        let label = format!("{} {count}", icon.with(label));
        match kind == dialog.list {
            true => spans.extend(theme::pill(&label, theme::get().accent)),
            false => spans.push(format!(" {label} ").dim()),
        }
    }
    frame.render_widget(Line::from(spans), tabs);
    let limits = history.limits;
    let used = format!(
        "{} of {} ",
        size(history.lists.bytes() as u64),
        size(limits.total_size as u64)
    );
    let used = Line::from(used.dim()).alignment(Alignment::Right);
    if inner.width >= 80 {
        frame.render_widget(used, tabs);
    }
    if let Some(field) = &dialog.renaming {
        list = draw_field(field, "Name", frame, list);
    }
    if dialog.len(history) == 0 {
        let what = match dialog.list {
            List::Files => "Files you open are listed here",
            List::Documents => "Documents you open or paste are kept here",
            List::Comparisons => "Comparisons are kept here",
        };
        return frame.render_widget(Line::from(format!("  {what}").dim()), list);
    }
    let rows = list.height.into();
    let first = first_on_view(dialog.selected, rows);
    let room = usize::from(list.width);
    let now = now();
    let row = |at: usize, name: String, facts: String, details: String| {
        let mark = match dialog.marked.contains(&at) {
            true => Icon::Marked.space().fg(theme::get().accent),
            false => "  ".into(),
        };
        let name = fit_start(name.chars(), room / 3);
        let left = room.saturating_sub(5 + width(&name) + width(&facts));
        let details = fit_start(details.chars(), left.saturating_sub(2));
        let space = " ".repeat(left - width(&details));
        Line::from(vec![
            mark,
            name.into(),
            "  ".into(),
            details.dim(),
            space.into(),
            format!("{facts} ").dim(),
        ])
    };
    let lines: Vec<Line> = match dialog.list {
        List::Files => {
            let files = history.lists.files.iter().enumerate();
            let on_view = files.skip(first).take(rows);
            let lines = on_view.map(|(at, file)| {
                let name = file.path.file_name().unwrap_or(file.path.as_os_str());
                let folder = file.path.parent().map(crate::files::short);
                row(
                    at,
                    printable(&name.to_string_lossy()),
                    ago(file.time, now),
                    printable(&folder.unwrap_or_default()),
                )
            });
            lines.collect()
        }
        kind => {
            let entries = history.lists.entries(kind).iter().enumerate();
            let on_view = entries.skip(first).take(rows);
            let lines = on_view.map(|(at, entry)| {
                let (name, facts, details) = describe(entry, now);
                row(at, name, facts, details)
            });
            lines.collect()
        }
    };
    draw_rows(lines, dialog.selected - first, true, frame, list);
    draw_scrollbar(frame, list, first, dialog.len(history));
}

/// The name of an entry, its size and age, and the start of its text.
fn describe(entry: &Entry, now: u64) -> (String, String, String) {
    let names = entry.documents.iter().map(|kept| kept.name.as_str());
    let names = names.collect::<Vec<_>>().join(" ↔ ");
    let name = printable(entry.title.as_deref().unwrap_or(&names));
    let total = entry.documents.iter().map(|kept| kept.size).sum();
    let is_cut = entry.documents.iter().any(|kept| kept.is_cut());
    let facts = format!(
        "{}{} · {}{}",
        size(total),
        if is_cut { ", cut" } else { "" },
        ago(entry.time, now),
        match entry.pinned {
            true => format!(" · {}", Icon::Pinned.with("pinned")),
            false => String::new(),
        },
    );
    let texts = entry.documents.iter().map(|kept| {
        let start: String = kept.text.chars().take(200).collect();
        start.split_whitespace().collect::<Vec<_>>().join(" ")
    });
    let details = printable(&texts.collect::<Vec<_>>().join(" ↔ "));
    (name, facts, details)
}
