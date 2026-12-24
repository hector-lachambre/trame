//! The texts of a stack, and the components of a layer in rows that take its whole width.

use crate::delta;
use crate::geometry::{Point, Rect};
use crate::model::{Change, Node};
use crate::shapes::Paint;
use crate::svg::{Anchor, Canvas, num};
use crate::text::{DESCRIPTION, Fonts, Style, Weight};

/// How a name and its description are written.
#[derive(Debug)]
pub struct Look {
    pub name: Style,
    /// First baseline under the top of the text.
    pub baseline: f64,
    /// From the last line of the name to the description.
    pub description: f64,
    /// Radius of the sign of a change, and the room it takes ahead of the name.
    pub sign: f64,
    pub sign_room: fn(Option<Change>) -> f64,
    /// Whether the sign stands in the margin, where the column leaves some room for it.
    pub has_margin: bool,
}

impl Look {
    /// What the sign takes from the width of the name.
    fn indent(&self, change: Option<Change>) -> f64 {
        if self.has_margin { 0.0 } else { (self.sign_room)(change) }
    }
}

pub const COMPONENT: Look = Look {
    name: Style { size: 20.0, weight: Weight::Medium, line_height: 26.0 },
    baseline: 20.0,
    description: 25.0,
    sign: delta::LABEL_SIGN,
    sign_room: delta::label_offset,
    has_margin: false,
};

/// Components of a row, at most.
pub const MOST: usize = 6;
/// Narrowest column, and the space it keeps on the sides of a text.
pub const NARROWEST: f64 = 144.0;
pub const INSETS: f64 = 40.0;
/// Widest text of a component, when the width of the page is still to choose.
pub const TEXT_LIMIT: f64 = 200.0;
const ROW_GAP: f64 = 24.0;
/// What one more row costs beside its height, and rows of different lengths: a label takes a second line to avoid them.
const ONE_MORE: f64 = 26.0;
const UNEVEN: f64 = 6.0;
const ICON: f64 = 32.0;
/// From the top of an icon to the top of its text.
const ICON_ROOM: f64 = 46.0;
/// How far a line between two texts goes past them.
const SEPARATOR: f64 = 3.0;
const RULE: f64 = 1.5;
/// Around a highlighted component: above and under it, on its sides, and between it and the next column.
const BOX_AIR: f64 = 12.0;
const BOX_SIDES: f64 = 20.0;
const BOX_GAP: f64 = 8.0;
const BOX_RADIUS: f64 = 12.0;
/// The ring that separates a sign from the accent colour.
const RING: f64 = 2.0;

/// Widths of a text that can wrap: its longest word, and everything on one line.
#[derive(Debug, Clone, Copy, Default)]
pub struct Widths {
    pub word: f64,
    pub line: f64,
}

impl Widths {
    pub fn of(name: &str, description: Option<&str>, change: Option<Change>, look: &Look, fonts: &Fonts) -> Self {
        let widths = |text: &str, style: Style| Widths {
            word: text.split_whitespace().map(|word| fonts.width(word, style)).fold(0.0, f64::max),
            line: fonts.width(text, style),
        };
        let sign = look.indent(change);
        let name = widths(name, look.name);
        let name = Widths { word: name.word + sign, line: name.line + sign };
        description.map_or(name, |text| name.max(widths(text, DESCRIPTION)))
    }

    pub fn max(self, other: Self) -> Self {
        Self { word: self.word.max(other.word), line: self.line.max(other.line) }
    }
}

/// A name and its description, broken into lines.
#[derive(Debug)]
pub struct Text {
    look: &'static Look,
    name: Vec<String>,
    description: Vec<String>,
    change: Option<Change>,
}

impl Text {
    pub fn new(
        name: &str,
        description: Option<&str>,
        change: Option<Change>,
        look: &'static Look,
        limit: f64,
        fonts: &Fonts,
    ) -> Self {
        let description = description.map(|text| fonts.wrap(text, DESCRIPTION, limit)).unwrap_or_default();
        Self { look, name: fonts.wrap(name, look.name, limit - look.indent(change)), description, change }
    }

    fn width(&self, fonts: &Fonts) -> f64 {
        let name = self.look.indent(self.change) + fonts.widest(&self.name, self.look.name);
        name.max(fonts.widest(&self.description, DESCRIPTION))
    }

    pub fn height(&self) -> f64 {
        self.look.name.line_height * self.name.len() as f64 + DESCRIPTION.line_height * self.description.len() as f64
    }

    /// Writes it around the middle of its height.
    pub fn draw_centered(&self, canvas: &mut Canvas, middle: Point, anchor: Anchor, paint: &Paint) {
        // A description is lighter than its name, so the middle of both looks lower than it is.
        let lift = if self.description.is_empty() { 0.0 } else { 1.0 };
        self.draw(canvas, Point::new(middle.x, middle.y - self.height() / 2.0 - lift), anchor, paint);
    }

    /// Writes it under `top`, after the sign of its change.
    fn draw(&self, canvas: &mut Canvas, top: Point, anchor: Anchor, paint: &Paint) {
        let Look { name: style, baseline, description, sign, sign_room, .. } = self.look;
        let theme = canvas.theme;
        let indent = self.look.indent(self.change);
        let is_centered = anchor == Anchor::Middle;
        let mut at = Point::new(top.x + if is_centered { indent / 2.0 } else { indent }, top.y + baseline);
        let is_on_accent = paint.fill == theme.accent;
        if let Some(change) = self.change {
            let width = canvas.fonts.widest(&self.name, *style);
            let left = if is_centered { at.x - width / 2.0 } else { at.x } - sign_room(self.change);
            let center = Point::new(left + sign, at.y - 0.36 * style.size);
            if is_on_accent {
                canvas.rect(Rect::centered(center, 0.0, 0.0).inflate(sign + RING), sign + RING, paint.name, None);
            }
            delta::draw_sign(canvas, change, center, *sign);
        }
        for line in &self.name {
            if self.change == Some(Change::Removed) {
                let color = if is_on_accent { paint.name } else { &theme.removed };
                delta::strike(canvas, line, at, *style, color, anchor);
            }
            canvas.text(line, at, *style, paint.name, anchor);
            at.y += style.line_height;
        }
        let first = Point::new(top.x, at.y - style.line_height + description);
        canvas.lines(&self.description, first, DESCRIPTION, paint.description, anchor);
    }
}

/// Components side by side, in columns of the same width.
pub struct Row<'a> {
    cells: Vec<(&'a Node, Text)>,
    pitch: f64,
    has_icons: bool,
    pub height: f64,
}

impl<'a> Row<'a> {
    fn new(components: &[&'a Node], width: f64, has_icons: bool, fonts: &Fonts) -> Self {
        let pitch = width / components.len() as f64;
        let text = |node: &&'a Node| {
            let limit = pitch - INSETS;
            (*node, Text::new(&node.title, node.description.as_deref(), node.change, &COMPONENT, limit, fonts))
        };
        let cells: Vec<_> = components.iter().map(text).collect();
        let tallest = cells.iter().map(|(_, text)| text.height()).fold(COMPONENT.name.line_height, f64::max);
        Self { cells, pitch, has_icons, height: tallest + if has_icons { ICON_ROOM } else { 0.0 } }
    }

    /// A component that has the whole width.
    pub fn alone(component: &'a Node, width: f64, has_icons: bool, fonts: &Fonts) -> Self {
        Self::new(&[component], width, has_icons, fonts)
    }

    /// Whether every word fits in its column.
    fn fits(&self, fonts: &Fonts) -> bool {
        self.cells.iter().all(|(_, text)| text.width(fonts) <= self.pitch - INSETS)
    }

    /// Draws the components from the left, around the middle of the row.
    pub fn draw<'t>(&self, canvas: &mut Canvas, left: Point, rule: &str, paint: impl Fn(&Node) -> Paint<'t>) {
        let top = left.y - self.height / 2.0;
        // The names stand on the same line, unless there is nothing else to align.
        let is_level = self.has_icons || self.cells.iter().any(|(_, text)| !text.description.is_empty());
        for (index, (node, text)) in self.cells.iter().enumerate() {
            let paint = paint(node);
            let x = left.x + (index as f64 + 0.5) * self.pitch;
            let icon_room = if self.has_icons { ICON_ROOM } else { 0.0 };
            let text_top = if is_level { top + icon_room } else { left.y - text.height() / 2.0 };
            if node.highlighted {
                let width = (text.width(canvas.fonts) + 2.0 * BOX_SIDES).min(self.pitch - 2.0 * BOX_GAP);
                let area = Rect::new(x - width / 2.0, text_top - icon_room, width, icon_room + text.height());
                let area = Rect { y: area.y - BOX_AIR, height: area.height + 2.0 * BOX_AIR, ..area };
                canvas.rect(area, BOX_RADIUS, paint.fill, None);
            }
            if let Some(icon) = node.icon.as_ref().filter(|_| self.has_icons) {
                canvas.icon(icon, Point::new(x, top + ICON / 2.0), ICON, paint.symbol);
            }
            text.draw(canvas, Point::new(x, text_top), Anchor::Middle, &paint);
        }
        if !self.has_icons {
            let half = self.height / 2.0 + SEPARATOR;
            let separator = |index: usize| {
                let x = left.x + index as f64 * self.pitch;
                format!("M{} {}V{}", num(x), num(left.y - half), num(left.y + half))
            };
            let separators: String = (1..self.cells.len()).map(separator).collect();
            if !separators.is_empty() {
                canvas.path(&separators, "none", Some((rule, RULE)));
            }
        }
    }
}

/// Breaks the components of a layer into rows, in their order. Low rows are better, and so are few rows of close lengths.
pub fn arrange<'a>(components: &[&'a Node], width: f64, has_icons: bool, fonts: &Fonts) -> Vec<Row<'a>> {
    let count = components.len();
    let most = ((width / NARROWEST) as usize).clamp(1, MOST);
    let row = |start: usize, length: usize| Row::new(&components[start..start + length], width, has_icons, fonts);
    // From the last component to the first one, what it costs to start a row there: its length, and the one of the next.
    let mut choices: Vec<Vec<Choice>> = vec![Vec::new(); count];
    for start in (0..count).rev() {
        for length in (1..=most.min(count - start)).rev() {
            let row = row(start, length);
            if length > 1 && !row.fits(fonts) {
                continue;
            }
            let step = |next: &Choice| next.cost + UNEVEN * (length.abs_diff(next.length) as f64).powi(2);
            let next = choices.get(start + length).and_then(|choices| cheapest(choices, step)).copied();
            let cost = row.height + ROW_GAP + ONE_MORE + next.as_ref().map_or(0.0, step);
            choices[start].push(Choice { length, cost, next: next.map_or(0, |next| next.length) });
        }
    }
    let mut rows = Vec::new();
    let mut start = 0;
    let mut next = choices.first().and_then(|choices| cheapest(choices, |choice| choice.cost)).copied();
    while let Some(choice) = next {
        rows.push(row(start, choice.length));
        start += choice.length;
        next = choices.get(start).and_then(|choices| choices.iter().find(|other| other.length == choice.next)).copied();
    }
    rows
}

/// A row that starts at some component.
#[derive(Debug, Clone, Copy)]
struct Choice {
    length: usize,
    /// Of this row and of all those that follow.
    cost: f64,
    /// Length of the next row.
    next: usize,
}

/// The longest rows come first, and win when nothing else makes a difference.
fn cheapest(choices: &[Choice], cost: impl Fn(&Choice) -> f64) -> Option<&Choice> {
    choices.iter().reduce(|best, other| if cost(other) < cost(best) { other } else { best })
}

/// Height of rows with the space between them.
pub fn height(rows: &[Row]) -> f64 {
    rows.iter().map(|row| row.height).sum::<f64>() + ROW_GAP * rows.len().saturating_sub(1) as f64
}

/// Draws rows one under the other, around the middle of their height.
pub fn draw<'t>(canvas: &mut Canvas, rows: &[Row], left: Point, rule: &str, paint: impl Fn(&Node) -> Paint<'t>) {
    let mut top = left.y - height(rows) / 2.0;
    for row in rows {
        row.draw(canvas, Point::new(left.x, top + row.height / 2.0), rule, &paint);
        top += row.height + ROW_GAP;
    }
}
