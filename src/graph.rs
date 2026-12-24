//! The document as a graph: a card for every open container, linked to those inside it.

use crate::outline::{Outline, Search};
use crate::text::{decode, fit_start, name, shown, width};
use crate::theme;
use jsonbro_core::{CoreError, NodeType};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use std::collections::HashMap;

/// Most nodes to draw. A picture of more is not one.
const BUDGET: usize = 3000;
/// Rows of a card that are on view at once.
const MAX_ROWS: usize = 12;
const MAX_LABEL: usize = 20;
const MAX_VALUE: usize = 30;
/// Columns between cards, for the links.
const GAP: i32 = 6;
/// Rows between cards.
const SPACE: i32 = 1;
/// A card is centered on its children unless they take more rows than this. Then it is
/// next to the first of them, or it would be far from everything.
const MAX_CENTERED: i32 = 60;

/// One value in a card.
struct Row {
    line: usize,
    label: String,
    value: String,
    kind: NodeType,
    /// The card of an open container.
    card: Option<usize>,
}

struct Card {
    line: usize,
    depth: usize,
    title: String,
    rows: Vec<Row>,
    /// The first row on view, when there are more than fit.
    first: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
impl Card {
    fn is_long(&self) -> bool {
        self.rows.len() > MAX_ROWS
    }
    /// Where a row is on the card, and of one that is not on view the edge nearest to it.
    fn row_y(&self, row: usize) -> i32 {
        if !self.is_long() {
            return self.y + 1 + row as i32;
        }
        let place = (row + 1).saturating_sub(self.first).min(MAX_ROWS + 1);
        self.y + 1 + place as i32
    }
}

/// Cards and where they are.
#[derive(Default)]
struct Layout {
    cards: Vec<Card>,
    /// For each line drawn as a row, its card and its place there.
    places: HashMap<usize, (usize, usize)>,
    /// The card of each open container.
    card_of: HashMap<usize, usize>,
    truncated: bool,
    nodes: usize,
}

impl Layout {
    fn new(outline: &Outline) -> Result<Self, CoreError> {
        let graph = outline.folds.graph(BUDGET)?;
        let mut layout = Self {
            truncated: graph.truncated,
            nodes: graph.nodes.len(),
            ..Self::default()
        };
        for node in &graph.nodes {
            if node.line == 0 || (node.expandable && !node.collapsed) {
                layout.card_of.insert(node.line, layout.cards.len());
                layout.cards.push(Card {
                    line: node.line,
                    depth: node.depth,
                    title: title(outline, node.line)?,
                    rows: Vec::new(),
                    first: 0,
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                });
            }
        }
        for edge in &graph.edges {
            let card = layout.card_of[&edge.from];
            let rows = &mut layout.cards[card].rows;
            layout.places.insert(edge.to, (card, rows.len()));
            rows.push(row(
                outline,
                edge.to,
                layout.card_of.get(&edge.to).copied(),
            )?);
        }
        if layout.cards[0].rows.is_empty() {
            // A document of one value, or a folded one.
            let mut only = row(outline, 0, None)?;
            only.label = String::new();
            layout.cards[0].rows.push(only);
        }
        if let Some(&(card, row)) = layout.places.get(&outline.cursor) {
            let card = &mut layout.cards[card];
            let last = card.rows.len().saturating_sub(MAX_ROWS);
            card.first = row.saturating_sub(MAX_ROWS / 2).min(last);
        }
        layout.place();
        Ok(layout)
    }

    fn place(&mut self) {
        let mut columns: Vec<i32> = Vec::new();
        for card in &mut self.cards {
            let label = card.rows.iter().map(|row| width(&row.label)).max();
            let value = card.rows.iter().map(|row| width(&row.value)).max();
            let (label, value) = (label.unwrap_or(0), value.unwrap_or(0));
            let inner = (label + usize::from(label > 0) * 2 + value).max(width(&card.title) + 2);
            card.width = inner as i32 + 4;
            let extra = if card.is_long() { 2 } else { 0 };
            card.height = (card.rows.len().min(MAX_ROWS) + extra) as i32 + 2;
            columns.resize(columns.len().max(card.depth + 1), 0);
            columns[card.depth] = columns[card.depth].max(card.width);
        }
        // Children come after their container, so going backwards they are done first.
        let children = |card: &Card| card.rows.iter().filter_map(|row| row.card).collect();
        let children: Vec<Vec<usize>> = self.cards.iter().map(children).collect();
        let mut below = vec![0; self.cards.len()];
        let mut block = vec![0; self.cards.len()];
        for at in (0..self.cards.len()).rev() {
            let inside: i32 = children[at].iter().map(|&child| block[child] + SPACE).sum();
            below[at] = (inside - SPACE).max(0);
            block[at] = self.cards[at].height.max(below[at]);
        }
        let mut top = vec![0; self.cards.len()];
        for at in 0..self.cards.len() {
            let card = &mut self.cards[at];
            card.x = columns[..card.depth].iter().map(|width| width + GAP).sum();
            let spare = block[at] - card.height;
            let spare = if block[at] > MAX_CENTERED {
                0
            } else {
                spare / 2
            };
            card.y = top[at] + spare;
            let mut next = top[at] + (block[at] - below[at]) / 2;
            for &child in &children[at] {
                top[child] = next;
                next += block[child] + SPACE;
            }
        }
    }

    /// The part of the picture a line is drawn in.
    fn area_of(&self, line: usize) -> Option<(i32, i32, i32, i32)> {
        match self.places.get(&line) {
            Some(&(card, row)) => {
                let card = &self.cards[card];
                Some((card.x, card.row_y(row), card.width, 1))
            }
            None => self.card_of.get(&line).map(|&card| {
                let card = &self.cards[card];
                (card.x, card.y, card.width, 1)
            }),
        }
    }
}

fn title(outline: &Outline, line: usize) -> Result<String, CoreError> {
    let node = outline.document.tree_node(line)?;
    let title = match (&node.key, node.index) {
        (Some(key), _) => name(key),
        (None, Some(index)) => {
            // `items[2]` says more than `2`.
            let parent = outline.document.line(line)?.parent.unwrap_or(0);
            let parent = outline.document.tree_node(parent)?;
            let parent = parent.key.as_ref().map_or("$".into(), name);
            format!("{}[{index}]", fit_start(parent.chars(), MAX_LABEL))
        }
        (None, None) => "$".into(),
    };
    let title = fit_start(title.chars(), MAX_LABEL + 8);
    Ok(theme::kind(node.node_type).content.into_owned() + &title)
}

fn row(outline: &Outline, line: usize, card: Option<usize>) -> Result<Row, CoreError> {
    let node = outline.document.tree_node(line)?;
    let label = match (&node.key, node.index) {
        (Some(key), _) => name(key),
        (None, Some(index)) => index.to_string(),
        (None, None) => String::new(),
    };
    Ok(Row {
        line,
        label: fit_start(label.chars(), MAX_LABEL),
        value: match node.value {
            Some(value) => fit_start(decode(value), MAX_VALUE),
            None => count(
                node.node_type,
                node.child_count,
                node.expandable && card.is_none(),
            ),
        },
        kind: node.node_type,
        card,
    })
}

/// How a container is written on one row.
pub fn count(kind: NodeType, children: usize, folded: bool) -> String {
    let mark = if folded { "▸ " } else { "" };
    let children = crate::text::grouped(children);
    match kind {
        NodeType::Array => format!("{mark}[{children}]"),
        _ => format!("{mark}{{{children}}}"),
    }
}

/// The view on the graph.
#[derive(Default)]
pub struct Canvas {
    /// The picture's column and row in the top left corner.
    x: i32,
    y: i32,
    /// Whether the cursor has to be brought on view.
    pub follow: bool,
    /// Whether a depth was chosen for this document already.
    framed: bool,
    layout: Layout,
    /// Where it was drawn last.
    area: Rect,
}

impl Canvas {
    /// Fold what would not fit in a picture, the first time a document is drawn.
    pub fn frame(&mut self, outline: &mut Outline) -> Result<(), CoreError> {
        if !self.framed {
            self.framed = true;
            self.follow = true;
            if outline.folds.graph(BUDGET)?.truncated {
                let depth = outline.document.depth_that_fits(BUDGET)?;
                outline.open_to(depth.max(1))?;
            }
        }
        Ok(())
    }

    pub fn pan(&mut self, columns: i32, rows: i32) {
        self.x += columns;
        self.y += rows;
    }

    /// How much is drawn, if that is not everything.
    pub fn drawn(&self) -> (usize, bool) {
        (self.layout.nodes, self.layout.truncated)
    }

    /// Move to the row above or below, going on to the next card of the same depth.
    pub fn move_rows(&mut self, outline: &mut Outline, by: isize) {
        self.follow = true;
        let layout = &self.layout;
        let Some(&(card, row)) = layout.places.get(&outline.cursor) else {
            // The root itself. Its rows are what is below it.
            if let (true, Some(first)) = (by > 0, layout.cards.first()) {
                let row = (by as usize - 1).min(first.rows.len() - 1);
                outline.cursor = first.rows[row].line;
            }
            return;
        };
        let (mut card, mut row) = (card, row as isize + by);
        let depth = layout.cards[card].depth;
        loop {
            let rows = layout.cards[card].rows.len() as isize;
            let next = if row < 0 {
                (0..card)
                    .rev()
                    .find(|&at| layout.cards[at].depth == depth)
                    .inspect(|&at| row += layout.cards[at].rows.len() as isize)
            } else if row >= rows {
                (card + 1..layout.cards.len())
                    .find(|&at| layout.cards[at].depth == depth)
                    .inspect(|_| row -= rows)
            } else {
                break;
            };
            match next {
                Some(next) => card = next,
                None => {
                    row = row.clamp(0, rows - 1);
                    break;
                }
            }
        }
        outline.cursor = layout.cards[card].rows[row as usize].line;
    }

    /// Open a container, or go to the first value inside it.
    pub fn enter(&mut self, outline: &mut Outline) -> Result<(), CoreError> {
        self.follow = true;
        outline.enter()
    }

    /// Go to the container around. It stays open, unlike in the tree.
    pub fn leave(&mut self, outline: &mut Outline) -> Result<(), CoreError> {
        self.follow = true;
        outline.step_out()
    }

    /// The line drawn at a place on the screen.
    pub fn line_at(&self, at: Position) -> Option<usize> {
        if !self.area.contains(at) {
            return None;
        }
        let x = i32::from(at.x - self.area.x) + self.x;
        let y = i32::from(at.y - self.area.y) + self.y;
        let inside = |card: &&Card| {
            (card.x..card.x + card.width).contains(&x)
                && (card.y..card.y + card.height).contains(&y)
        };
        let card = self.layout.cards.iter().find(inside)?;
        let skipped = i32::from(card.is_long());
        let row = usize::try_from(y - card.y - 1 - skipped).ok();
        let shown = MAX_ROWS.min(card.rows.len());
        match row.filter(|&row| row < shown) {
            Some(row) => Some(card.rows[card.first + row].line),
            None => Some(card.line),
        }
    }

    pub fn draw(
        &mut self,
        outline: &mut Outline,
        search: Option<&Search>,
        buffer: &mut Buffer,
        area: Rect,
    ) -> Result<(), CoreError> {
        self.area = area;
        self.layout = Layout::new(outline)?;
        // A search can lead to a node past the budget. The nearest one drawn is around it.
        while self.layout.area_of(outline.cursor).is_none() && outline.cursor > 0 {
            outline.step_out()?;
        }
        if std::mem::take(&mut self.follow) {
            self.bring_on_view(outline.cursor);
        }
        let mut pen = Pen {
            buffer,
            area,
            x: self.x,
            y: self.y,
        };
        self.draw_links(outline, &mut pen);
        for card in &self.layout.cards {
            draw_card(card, outline, search, &mut pen);
        }
        Ok(())
    }

    /// Move the view as little as needed to have the cursor on it.
    fn bring_on_view(&mut self, line: usize) {
        let (columns, rows) = (i32::from(self.area.width), i32::from(self.area.height));
        let mut show = |(x, y, width, height): (i32, i32, i32, i32)| {
            let near = |view: i32, room: i32, start: i32, size: i32, margin: i32| {
                let margin = margin.min(((room - size) / 2).max(0));
                view.max(start + size + margin - room).min(start - margin)
            };
            self.x = near(self.x, columns, x, width, 2);
            self.y = near(self.y, rows, y, height, 2);
        };
        // First what it leads to, then its own card, then itself. The last one wins.
        let whole = |card: &Card| (card.x, card.y, card.width, card.height);
        let layout = &self.layout;
        if let Some(&card) = layout.card_of.get(&line) {
            show(whole(&layout.cards[card]));
        }
        if let Some(&(card, _)) = layout.places.get(&line) {
            show(whole(&layout.cards[card]));
        }
        if let Some(area) = layout.area_of(line) {
            show(area);
        }
    }

    fn draw_links(&self, outline: &Outline, pen: &mut Pen<'_>) {
        // Which containers lead to the cursor.
        let mut way = vec![outline.cursor];
        while let Ok(Some(parent)) = outline.document.line(way[way.len() - 1]).map(|l| l.parent) {
            way.push(parent);
        }
        let mut widths: Vec<i32> = Vec::new();
        for card in &self.layout.cards {
            widths.resize(widths.len().max(card.depth + 1), 0);
            widths[card.depth] = widths[card.depth].max(card.width);
        }
        let mut links = Links::default();
        for card in &self.layout.cards {
            // Links of one card share a vertical line halfway to the next column.
            let trunk = card.x + widths[card.depth] + GAP / 2 - 1;
            for (at, row) in card.rows.iter().enumerate() {
                let Some(child) = row.card.map(|child| &self.layout.cards[child]) else {
                    continue;
                };
                let (from, to) = (card.row_y(at), child.y + 1);
                let left = pen.x.max(card.x + card.width);
                let right = (pen.x + i32::from(pen.area.width)).min(child.x);
                let top = pen.y - 1;
                let bottom = pen.y + i32::from(pen.area.height);
                if left > right || from.max(to) < top || from.min(to) > bottom {
                    continue;
                }
                let lit = way.contains(&row.line);
                for x in left..right {
                    let y = if x < trunk { from } else { to };
                    if x != trunk {
                        links.add(x, y, LEFT | RIGHT, lit);
                    }
                }
                links.add(trunk, from, LEFT, lit);
                links.add(trunk, to, RIGHT, lit);
                for y in from.min(to).max(top)..=from.max(to).min(bottom) {
                    let up = if y > from.min(to) { UP } else { 0 };
                    let down = if y < from.max(to) { DOWN } else { 0 };
                    links.add(trunk, y, up | down, lit);
                }
            }
        }
        for ((x, y), (sides, lit)) in links.cells {
            let style = if lit {
                Style::new().fg(theme::get().accent)
            } else {
                theme::dim()
            };
            pen.put(x, y, corner(sides), style);
        }
    }
}

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// Cells that links go through, with the sides they touch.
#[derive(Default)]
struct Links {
    cells: HashMap<(i32, i32), (u8, bool)>,
}
impl Links {
    fn add(&mut self, x: i32, y: i32, sides: u8, lit: bool) {
        let cell = self.cells.entry((x, y)).or_default();
        cell.0 |= sides;
        cell.1 |= lit;
    }
}

fn corner(sides: u8) -> char {
    const UP_DOWN: u8 = UP | DOWN;
    const LEFT_RIGHT: u8 = LEFT | RIGHT;
    match sides {
        0 => ' ',
        LEFT | RIGHT | LEFT_RIGHT => '─',
        UP | DOWN | UP_DOWN => '│',
        5 => '╯',
        6 => '╮',
        9 => '╰',
        10 => '╭',
        7 => '┤',
        11 => '├',
        13 => '┴',
        14 => '┬',
        _ => '┼',
    }
}

/// Draws on the part of the picture that is on view.
struct Pen<'a> {
    buffer: &'a mut Buffer,
    area: Rect,
    x: i32,
    y: i32,
}
impl Pen<'_> {
    fn put(&mut self, x: i32, y: i32, glyph: char, style: Style) {
        let glyph_width = shown(glyph).1 as i32;
        let (x, y) = (x - self.x, y - self.y);
        let (columns, rows) = (i32::from(self.area.width), i32::from(self.area.height));
        if x < 0 || x + glyph_width > columns || y < 0 || y >= rows {
            return;
        }
        let at = (self.area.x + x as u16, self.area.y + y as u16);
        self.buffer.set_string(at.0, at.1, glyph.to_string(), style);
    }
    fn write(&mut self, mut x: i32, y: i32, text: &str, style: Style) {
        for character in text.chars() {
            self.put(x, y, character, style);
            x += shown(character).1 as i32;
        }
    }
}

fn draw_card(card: &Card, outline: &Outline, search: Option<&Search>, pen: &mut Pen<'_>) {
    let cursor = outline.cursor;
    let bottom = pen.y + i32::from(pen.area.height);
    let right = pen.x + i32::from(pen.area.width);
    if card.y >= bottom || card.y + card.height <= pen.y || card.x >= right {
        return;
    }
    let active = card.line == cursor || card.rows.iter().any(|row| row.line == cursor);
    let frame = if active {
        Style::new().fg(theme::get().accent)
    } else {
        theme::dim()
    };
    let (left, end) = (card.x, card.x + card.width - 1);
    let last = card.y + card.height - 1;
    for x in left + 1..end {
        pen.put(x, card.y, '─', frame);
        pen.put(x, last, '─', frame);
    }
    for (x, y, glyph) in [
        (left, card.y, '╭'),
        (end, card.y, '╮'),
        (left, last, '╰'),
        (end, last, '╯'),
    ] {
        pen.put(x, y, glyph, frame);
    }
    for y in card.y + 1..last {
        // Clear what is behind, and draw the sides.
        for x in left + 1..end {
            pen.put(x, y, ' ', Style::new());
        }
        pen.put(left, y, '│', frame);
        pen.put(end, y, '│', frame);
    }
    if card.depth > 0 {
        pen.put(left, card.y + 1, '┤', frame);
    }
    let style = match card.line == cursor {
        true => theme::selected(true),
        false => Style::new().add_modifier(Modifier::BOLD),
    };
    pen.write(left + 2, card.y, &format!(" {} ", card.title), style);

    let label = card.rows.iter().map(|row| width(&row.label)).max();
    let label = label.map_or(0, |label| label + usize::from(label > 0) * 2) as i32;
    let shown = card.first..(card.first + MAX_ROWS).min(card.rows.len());
    if card.is_long() {
        let more = |count: usize, mark: &str| match count {
            0 => String::new(),
            count => format!("{mark} {} more", crate::text::grouped(count)),
        };
        let above = more(shown.start, "↑");
        let below = more(card.rows.len() - shown.end, "↓");
        pen.write(left + 2, card.y + 1, &above, theme::dim());
        pen.write(left + 2, last - 1, &below, theme::dim());
    }
    for at in shown {
        let row = &card.rows[at];
        let y = card.row_y(at);
        let selected = |style: Style| match row.line == cursor {
            true => theme::selected(true),
            false => style,
        };
        if row.line == cursor {
            pen.write(
                left + 1,
                y,
                &" ".repeat(card.width as usize - 2),
                selected(Style::new()),
            );
        }
        let found = search.map(|search| search.styles(&outline.document, row.line));
        let [label_found, value_found] = found.unwrap_or_default();
        let label_style = label_found.unwrap_or(selected(theme::key()));
        pen.write(left + 2, y, &row.label, label_style);
        pen.write(
            left + 2 + label,
            y,
            &row.value,
            value_found.unwrap_or(selected(theme::value(row.kind))),
        );
        if row.card.is_some() {
            pen.put(end, y, '├', frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Loaded;
    use jsonbro_core::ClosingLines;

    fn outline(text: &str) -> Outline {
        let loaded = Loaded::from_bytes("test", text.as_bytes(), Default::default()).unwrap();
        Outline::new(loaded.formatted, ClosingLines::Hide).unwrap()
    }
    fn draw(canvas: &mut Canvas, outline: &mut Outline, width: u16, height: u16) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        canvas.draw(outline, None, &mut buffer, area).unwrap();
        let rows = buffer.content().chunks(width.into());
        rows.map(|row| {
            let row: String = row.iter().map(|cell| cell.symbol()).collect();
            row.trim_end().to_owned()
        })
        .collect()
    }

    const NESTED: &str = r#"{"id": 7, "user": {"name": "Ada"}, "tags": ["x", "y"]}"#;

    #[test]
    fn containers_are_cards_linked_from_their_rows() {
        let drawn = draw(&mut Canvas::default(), &mut outline(NESTED), 44, 8);
        assert_eq!(
            drawn,
            [
                "                   ╭─ ◆ user ────╮",
                "╭─ ◆ $ ─────╮  ╭───┤ name  \"Ada\" │",
                "│ id    7   │  │   ╰─────────────╯",
                "│ user  {1} ├──╯",
                "│ tags  [2] ├──╮   ╭─ ≡ tags ─╮",
                "╰───────────╯  ╰───┤ 0  \"x\"   │",
                "                   │ 1  \"y\"   │",
                "                   ╰──────────╯",
            ]
        );
    }

    #[test]
    fn a_folded_container_is_only_a_row() {
        let mut outline = outline(NESTED);
        outline.open_to(1).unwrap();
        let drawn = draw(&mut Canvas::default(), &mut outline, 44, 6).join("\n");
        assert!(drawn.contains("user  ▸ {1}"), "{drawn}");
        assert!(!drawn.contains("Ada"));
    }

    #[test]
    fn arrows_walk_rows_cards_and_levels() {
        let mut outline = outline(NESTED);
        let mut canvas = Canvas::default();
        draw(&mut canvas, &mut outline, 44, 8);
        canvas.move_rows(&mut outline, 1);
        assert_eq!(outline.path(), "$.id");
        canvas.move_rows(&mut outline, 1);
        canvas.enter(&mut outline).unwrap();
        assert_eq!(outline.path(), "$.user.name");
        // Past the end of the card is the next one at this depth.
        canvas.move_rows(&mut outline, 1);
        assert_eq!(outline.path(), "$.tags[0]");
        canvas.move_rows(&mut outline, 100);
        assert_eq!(outline.path(), "$.tags[1]");
        canvas.move_rows(&mut outline, -2);
        assert_eq!(outline.path(), "$.user.name");
        canvas.leave(&mut outline).unwrap();
        assert_eq!(outline.path(), "$.user");
        canvas.leave(&mut outline).unwrap();
        assert_eq!(outline.path(), "$");
    }

    #[test]
    fn cards_never_overlap() {
        let wide: Vec<_> = (0..30)
            .map(|n| format!("{{\"k{n}\": [{n}, {{}}]}}"))
            .collect();
        let text = format!(
            "{{\"a\": [{}], \"b\": {NESTED}, \"c\": [[], [[1]]]}}",
            wide.join(",")
        );
        let layout = Layout::new(&outline(&text)).unwrap();
        assert!(layout.cards.len() > 60);
        for (at, a) in layout.cards.iter().enumerate() {
            for b in &layout.cards[..at] {
                let apart = a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y;
                assert!(apart, "{} and {}", a.title, b.title);
            }
        }
    }

    #[test]
    fn the_selected_row_of_a_long_card_is_on_view_and_can_be_clicked() {
        let items: Vec<_> = (0..500).map(|n| n.to_string()).collect();
        let mut outline = outline(&format!("[{}]", items.join(",")));
        let mut canvas = Canvas::default();
        draw(&mut canvas, &mut outline, 40, 20);
        canvas.move_rows(&mut outline, 251);
        assert_eq!(outline.path(), "$[250]");
        let drawn = draw(&mut canvas, &mut outline, 40, 20);
        let y = drawn.iter().position(|row| row.contains("250")).unwrap();
        assert!(
            drawn.iter().any(|row| row.contains("↓ 244 more")),
            "{drawn:?}"
        );
        let x = drawn[y].chars().position(|c| c == '2').unwrap();
        let line = canvas.line_at(Position::new(x as u16, y as u16));
        assert_eq!(line, Some(outline.cursor));
    }

    #[test]
    fn a_large_document_is_folded_until_it_fits() {
        let items: Vec<_> = (0..2000).map(|n| format!("{{\"v\": {n}}}")).collect();
        let mut outline = outline(&format!("{{\"all\": [{}]}}", items.join(",")));
        let mut canvas = Canvas::default();
        canvas.frame(&mut outline).unwrap();
        draw(&mut canvas, &mut outline, 60, 20);
        assert_eq!(canvas.drawn(), (2002, false));
        // Opening more than fits says so, and only what is drawn can be selected.
        outline.open_all().unwrap();
        outline.move_rows(isize::MAX);
        draw(&mut canvas, &mut outline, 60, 20);
        assert_eq!(canvas.drawn(), (BUDGET, true));
        assert!(canvas.layout.area_of(outline.cursor).is_some());
    }

    #[test]
    fn a_single_value_is_a_card() {
        let drawn = draw(&mut Canvas::default(), &mut outline("\"hi\""), 20, 3);
        assert_eq!(drawn, ["╭─ “ $ ─╮", "│ \"hi\"  │", "╰───────╯"]);
    }
}
