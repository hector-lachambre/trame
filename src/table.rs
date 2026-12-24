//! Entities: a table of fields, and the crow's foot notation at both ends of a relation.

use crate::delta;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Change, Count, Diagram, Edge, Field, Node, Relation, Role};
use crate::shapes::{Content, Paint, ceil8};
use crate::svg::{Anchor, Canvas, Link, num};
use crate::text::{Fonts, NAME, Style, Weight};

const FIELD: Style = Style { size: 19.0, weight: Weight::Regular, line_height: 32.0 };
const KEY_FIELD: Style = Style { weight: Weight::Medium, ..FIELD };
const MARK: Style = Style { size: 17.0, weight: Weight::SemiBold, line_height: 32.0 };
const NULL: &str = "NULL";
const NULL_STYLE: Style = Style { size: 15.0, weight: Weight::Medium, line_height: 32.0 };
const NULL_GAP: f64 = 10.0;

const HEADER: f64 = 56.0;
const PADDING: f64 = 20.0;
const COLUMN_GAP: f64 = 16.0;
const RADIUS: f64 = 16.0;
/// Space above the first field and under the last one.
const BODY_PADDING: f64 = 8.0;
const NARROWEST: f64 = 200.0;
/// Room for the sign of a field that changes, and what the colour of its row leaves on both sides.
const SIGNS: f64 = 28.0;
const ROW_INSET: f64 = 8.0;
/// Room around an entity for its relation with itself.
const LOOP: f64 = 48.0;
/// Where this relation touches the entity, from its top right corner.
const LOOP_REACH: f64 = 28.0;
/// Length of the symbol at the end of a relation.
pub const SYMBOL: f64 = 32.0;
/// Room of its ink, along the relation and across it.
pub const SYMBOL_INK: (f64, f64) = (28.0, 18.0);

/// Side of the triangle that says which way a label reads, and the width it takes with its gap.
const TRIANGLE: f64 = 10.0;
pub const READING_MARK: f64 = TRIANGLE + 6.0;

/// Whether an element is drawn as a table. Without any field, an entity is a plain box.
pub fn is_table(node: &Node) -> bool {
    node.role == Role::Entity && !node.fields.is_empty()
}

/// Space kept inside the area of an entity, around its outline.
pub fn halo(node: &Node) -> f64 {
    if node.own_relation.is_some() { LOOP } else { 0.0 }
}

/// The columns of a table: marks, names, types. All the tables of a diagram share them, so that the eye goes
/// from one to the next without looking for them.
struct Columns {
    /// Room for the signs of what changes.
    signs: f64,
    marks: f64,
    names: f64,
    kinds: f64,
}

impl Columns {
    fn of(diagram: &Diagram, fonts: &Fonts) -> Self {
        let fields = || diagram.nodes.iter().flat_map(|node| &node.fields);
        let widest = |width: &dyn Fn(&Field) -> f64| fields().map(width).fold(0.0, f64::max).ceil();
        Self {
            signs: if fields().any(|field| field.change.is_some()) { SIGNS } else { 0.0 },
            marks: widest(&|field| fonts.width(&marks(field), MARK)),
            names: widest(&|field| fonts.width(&field.name, name_style(field))),
            kinds: widest(&|field| {
                let null = if field.null { null_offset(field, fonts) + fonts.width(NULL, NULL_STYLE) } else { 0.0 };
                field.kind.as_ref().map_or(0.0, |kind| fonts.width(kind, FIELD)).max(null)
            }),
        }
    }

    /// Where the marks, the names and the types start, from the left of the table.
    fn starts(&self) -> [f64; 3] {
        let after = |width: f64| if width > 0.0 { width + COLUMN_GAP } else { 0.0 };
        let marks = self.signs;
        [marks, marks + after(self.marks), marks + after(self.marks) + after(self.names)]
    }

    fn width(&self) -> f64 {
        let [_, _, kinds] = self.starts();
        if self.kinds > 0.0 { kinds + self.kinds } else { kinds - COLUMN_GAP }
    }
}

/// Where `NULL` starts, from the left of the types.
fn null_offset(field: &Field, fonts: &Fonts) -> f64 {
    field.kind.as_ref().map_or(0.0, |kind| fonts.width(kind, FIELD).ceil() + NULL_GAP)
}

fn name_style(field: &Field) -> Style {
    if field.key { KEY_FIELD } else { FIELD }
}

/// The usual abbreviations: primary key, foreign key, unique key.
fn marks(field: &Field) -> String {
    let marks = [(field.key, "PK"), (field.foreign, "FK"), (field.unique, "UK")];
    marks.into_iter().filter(|(is_set, _)| *is_set).map(|(_, mark)| mark).collect::<Vec<_>>().join(" ")
}

/// Size of a table, before it takes the width that all of them share.
pub fn measure(node: &Node, fonts: &Fonts) -> Size {
    let width = fonts.width(&node.title, NAME) + 2.0 * PADDING;
    let height = HEADER + 2.0 * BODY_PADDING + FIELD.line_height * node.fields.len() as f64;
    Size { width: ceil8(width.max(NARROWEST)), height: ceil8(height) }
}

/// Gives all the tables the same width. The relation of an entity with itself takes some room around it.
pub fn settle(diagram: &Diagram, contents: &mut [Content], fonts: &Fonts) {
    let tables = diagram.nodes.iter().zip(contents.iter()).filter(|(node, _)| is_table(node));
    let body = ceil8(Columns::of(diagram, fonts).width() + 2.0 * PADDING);
    let widest = tables.map(|(_, content)| content.size.width).fold(body, f64::max);
    for (node, content) in diagram.nodes.iter().zip(contents) {
        let width = if is_table(node) { widest } else { content.size.width };
        let around = 2.0 * halo(node);
        content.size = Size { width: width + around, height: content.size.height + around };
    }
}

/// Paints a table in `rect`, its outline.
pub fn draw(canvas: &mut Canvas, diagram: &Diagram, node: &Node, rect: Rect) {
    let theme = canvas.theme;
    let usual = Paint::of(node, theme);
    let paint = if diagram.delta { delta::paint(node, theme) } else { usual };
    let is_marked = node.highlighted || node.change.is_some();
    let band = if is_marked { paint.fill } else { &theme.shape };
    let outline = Some((paint.line, paint.width));
    let Rect { x, y, .. } = rect;
    let (right, low, r) = (rect.right(), y + HEADER, RADIUS);
    let inside = if node.change == Some(Change::Removed) { "none" } else { &theme.surface };
    canvas.rect(rect, RADIUS, inside, None);
    let header = format!(
        "M{} {}V{}Q{} {} {} {}H{}Q{} {} {} {}V{}Z",
        num(x),
        num(low),
        num(y + r),
        num(x),
        num(y),
        num(x + r),
        num(y),
        num(right - r),
        num(right),
        num(y),
        num(right),
        num(y + r),
        num(low)
    );
    canvas.path(&header, band, None);
    canvas.path(&format!("M{} {}H{}", num(x), num(low), num(right)), "none", outline);
    canvas.rect(rect, RADIUS, "none", outline);
    let at = Point::new(x + PADDING, y + HEADER / 2.0 + 8.0);
    if node.change == Some(Change::Removed) {
        delta::strike(canvas, &node.title, at, NAME, paint.line, Anchor::Start);
    }
    write(canvas, &node.title, at, NAME, paint.name);

    let [marked, names, kinds] = Columns::of(diagram, canvas.fonts).starts().map(|start| x + PADDING + start);
    for (row, field) in node.fields.iter().enumerate() {
        let baseline = low + BODY_PADDING + FIELD.line_height * (row as f64 + 0.5) + 6.5;
        if let Some(change) = field.change {
            let area = Rect::new(
                x + ROW_INSET,
                baseline - 6.5 - FIELD.line_height / 2.0,
                rect.width - 2.0 * ROW_INSET,
                FIELD.line_height,
            );
            delta::draw_row(canvas, change, area, Point::new(x + PADDING, baseline - 6.5));
            if change == Change::Removed {
                delta::strike(
                    canvas,
                    &field.name,
                    Point::new(names, baseline),
                    name_style(field),
                    &theme.removed,
                    Anchor::Start,
                );
            }
        }
        // What stays the same steps back.
        let is_quiet = diagram.delta && field.change.is_none() && node.change != Some(Change::Added);
        let ink = if is_quiet { &theme.secondary } else { &theme.ink };
        write(canvas, &marks(field), Point::new(marked, baseline - 0.5), MARK, &theme.symbol);
        write(canvas, &field.name, Point::new(names, baseline), name_style(field), ink);
        write(canvas, field.kind.as_deref().unwrap_or_default(), Point::new(kinds, baseline), FIELD, &theme.secondary);
        if field.null {
            let start = kinds + null_offset(field, canvas.fonts);
            write(canvas, NULL, Point::new(start, baseline), NULL_STYLE, &theme.secondary);
        }
    }
}

fn write(canvas: &mut Canvas, text: &str, at: Point, style: Style, color: &str) {
    if !text.is_empty() {
        canvas.text(text, at, style, color, Anchor::Start);
    }
}

/// The label of a relation, next to its run `from` `to`. When it is marked, a triangle points where it leads, as
/// in UML.
pub fn draw_label(
    canvas: &mut Canvas,
    edge: &Edge,
    area: Rect,
    (from, to): (Point, Point),
    is_marked: bool,
    (style, color): (Style, &str),
) {
    let Some(label) = &edge.label else { return };
    let theme = canvas.theme;
    let baseline = area.bottom() - 5.0;
    let is_flat = (from.y - to.y).abs() < 1.0;
    // The triangle stands ahead of the text along a flat run, and between the text and an upright one. Without it, the
    // text takes its place.
    let mark_first = if is_flat { to.x < from.x } else { from.x < area.x };
    let lead = match (is_marked, is_flat) {
        (false, true) => READING_MARK / 2.0,
        (false, false) if !mark_first => READING_MARK,
        _ => 0.0,
    };
    let area = delta::draw_label_sign(canvas, edge, Rect { x: area.x + lead, ..area });
    let text = area.width - READING_MARK;
    let start = area.x + if is_marked && mark_first { READING_MARK } else { 0.0 };
    let at = Point::new(start, baseline);
    if edge.change == Some(Change::Removed) {
        delta::strike(canvas, label, at, style, &theme.removed, Anchor::Start);
    }
    write(canvas, label, at, style, &theme.ink);
    if is_marked {
        let half = TRIANGLE / 2.0;
        let x = if mark_first { area.x + half } else { area.x + text + READING_MARK - half };
        let y = baseline - 5.5;
        let (dx, dy) = if is_flat { ((to.x - from.x).signum(), 0.0) } else { (0.0, (to.y - from.y).signum()) };
        let corner = |along: f64, across: f64| {
            format!("{} {}", num(x + dx * along - dy * across), num(y + dy * along + dx * across))
        };
        canvas.path(&format!("M{}L{}L{}Z", corner(half, 0.0), corner(-half, half), corner(-half, -half)), color, None);
    }
}

/// The relation of an entity with itself: around its top right corner, from its right side to its top.
pub fn draw_loop(canvas: &mut Canvas, relation: Relation, rect: Rect, backdrop: &str, stroke: (&str, f64)) {
    let reach = LOOP - 8.0;
    let corners = [
        Point::new(rect.right() - LOOP_REACH, rect.y),
        Point::new(rect.right() - LOOP_REACH, rect.y - reach),
        Point::new(rect.right() + reach, rect.y - reach),
        Point::new(rect.right() + reach, rect.y + LOOP_REACH),
        Point::new(rect.right(), rect.y + LOOP_REACH),
    ];
    draw_relation(canvas, relation, &corners, reach - SYMBOL, |_| backdrop, stroke);
}

/// A relation along `corners`, with the symbol of each count at its end.
pub fn draw_relation<'t>(
    canvas: &mut Canvas,
    relation: Relation,
    corners: &[Point],
    radius: f64,
    backdrop: impl Fn(Point) -> &'t str,
    stroke: (&str, f64),
) {
    canvas.link_in(&Link::plain(corners, radius, SYMBOL), stroke.0, stroke.1);
    let last = corners.len() - 1;
    let ends = [(relation.from, corners[0], corners[1]), (relation.to, corners[last], corners[last - 1])];
    for (count, tip, before) in ends {
        let length = tip.distance(before).max(1e-9);
        let (dx, dy) = ((before.x - tip.x) / length, (before.y - tip.y) / length);
        // `along` goes away from the entity, `across` is square to the relation.
        let at =
            |along: f64, across: f64| Point::new(tip.x + dx * along - dy * across, tip.y + dy * along + dx * across);
        let stroke = Some(stroke);
        let line = |a: Point, b: Point| format!("M{} {}L{} {}", num(a.x), num(a.y), num(b.x), num(b.y));
        let bar = |along: f64| line(at(along, -8.0), at(along, 8.0));
        let foot = format!("{}{}", line(at(15.0, 0.0), at(0.0, -9.0)), line(at(15.0, 0.0), at(0.0, 9.0)));
        let (data, ring) = match count {
            Count::One => (format!("{}{}", bar(10.0), bar(17.0)), None),
            Count::ZeroOrOne => (bar(10.0), Some(22.0)),
            Count::OneOrMany => (format!("{foot}{}", bar(21.0)), None),
            Count::ZeroOrMany => (foot, Some(21.0)),
        };
        if let Some(along) = ring {
            let center = at(along, 0.0);
            canvas.rect(Rect::centered(center, 12.0, 12.0), 6.0, backdrop(center), stroke);
        }
        canvas.path(&data, "none", stroke);
    }
}
