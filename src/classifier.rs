//! Classes, interfaces and enumerations: a header, then a compartment for the attributes and one for the operations.

use crate::geometry::{Point, Rect, Size};
use crate::model::{Class, Diagram, Endpoint, Member, Node, NodeId, Tip};
use crate::shapes::{Content, Paint, ceil8};
use crate::svg::{Anchor, Canvas, OUTLINE_WIDTH, Run, num};
use crate::text::{Fonts, NAME, Style, Weight};
use crate::theme::Theme;

const TEXT: Style = Style { size: 19.0, weight: Weight::Regular, line_height: 32.0 };
const OPERATION: Style = Style { weight: Weight::Medium, ..TEXT };
const ABSTRACT_OPERATION: Style = Style { weight: Weight::MediumItalic, ..TEXT };
const ABSTRACT_NAME: Style = Style { weight: Weight::SemiBoldItalic, ..NAME };
const STEREOTYPE: Style = Style { size: 18.0, weight: Weight::Medium, line_height: 24.0 };
const SIGN: Style = Style { size: 20.0, weight: Weight::SemiBold, line_height: 32.0 };

const RADIUS: f64 = 16.0;
const PADDING: f64 = 20.0;
const HEADER: f64 = 56.0;
/// What the line above the name adds to the header.
const STEREOTYPE_HEIGHT: f64 = 24.0;
/// Space above the first member and under the last one.
const BODY_PADDING: f64 = 8.0;
/// Lines that continue a member stand closer.
const CONTINUATION: f64 = 24.0;
const NARROWEST: f64 = 240.0;
/// Past this width, the longest members take several lines.
const WIDEST: f64 = 480.0;
/// Middle of the signs, start of the members, and start of the lines that continue them.
const SIGNS: f64 = 28.0;
const MEMBERS: f64 = 48.0;
const CONTINUED: f64 = 72.0;
const COLUMN_GAP: f64 = 16.0;
const NARROWEST_COLUMN: f64 = 104.0;
/// Longer than this, an attribute or an operation without parameters does not move the types of the others.
const SHORT: f64 = 144.0;
/// Same for an operation with its parameters.
const LONG: f64 = 288.0;
/// How far a class can move its types to be in line with the others.
const ALIGNMENT: f64 = 48.0;

/// A part of a line, and where it starts from the left of the box.
#[derive(Debug, Clone)]
struct Piece {
    text: String,
    style: Style,
    is_type: bool,
}

#[derive(Debug, Clone)]
struct Line {
    x: f64,
    pieces: Vec<Piece>,
}

impl Line {
    fn new(x: f64) -> Self {
        Self { x, pieces: Vec::new() }
    }

    fn width(&self, fonts: &Fonts) -> f64 {
        self.pieces.iter().map(|piece| fonts.width(&piece.text, piece.style)).sum()
    }

    fn right(&self, fonts: &Fonts) -> f64 {
        self.x + self.width(fonts)
    }
}

/// A member: its sign, its lines, and its type in the column of the types.
#[derive(Debug, Clone)]
struct Row {
    sign: Option<char>,
    lines: Vec<Line>,
    kind: Option<Line>,
}

/// What stands under the header, ready to be written.
#[derive(Debug, Clone, Default)]
pub struct Body {
    compartments: Vec<Vec<Row>>,
}

fn piece(text: impl Into<String>, style: Style, is_type: bool) -> Piece {
    Piece { text: text.into(), style, is_type }
}

/// What comes before the type of a member, in parts that a line can end after.
fn left_part(member: &Member) -> Vec<Vec<Piece>> {
    let colon = if member.kind.is_some() { ":" } else { "" };
    let style = if member.is_abstract { ABSTRACT_OPERATION } else { OPERATION };
    let name = &member.name;
    let Some(parameters) = &member.parameters else { return vec![vec![piece(format!("{name}{colon}"), TEXT, false)]] };
    if parameters.is_empty() {
        return vec![vec![piece(format!("{name}(){colon}"), style, false)]];
    }
    let around = if member.is_abstract { style } else { TEXT };
    let mut parts = vec![vec![piece(name, style, false), piece("(", around, false)]];
    for (index, parameter) in parameters.iter().enumerate() {
        let is_last = index + 1 == parameters.len();
        let close = if is_last { format!("){colon}") } else { ", ".to_owned() };
        let around = if is_last { around } else { TEXT };
        parts.push(match &parameter.kind {
            None => vec![piece(&parameter.name, TEXT, false), piece(close, around, false)],
            Some(kind) => vec![
                piece(format!("{}: ", parameter.name), TEXT, false),
                piece(kind, TEXT, true),
                piece(close, around, false),
            ],
        });
    }
    parts
}

fn width(parts: &[Vec<Piece>], fonts: &Fonts) -> f64 {
    parts.iter().flatten().map(|piece| fonts.width(&piece.text, piece.style)).sum()
}

/// The width of what comes before the type of a member, when it has one.
fn typed_width(member: &Member, fonts: &Fonts) -> Option<f64> {
    member.kind.is_some().then(|| width(&left_part(member), fonts))
}

fn column(widest: f64) -> f64 {
    MEMBERS + ceil8(widest + COLUMN_GAP)
}

fn widest(widths: impl Iterator<Item = f64>, limit: f64) -> Option<f64> {
    widths.filter(|width| *width <= limit).reduce(f64::max)
}

/// Where the types start: those of the attributes, of the short operations, then of the ones with parameters.
#[derive(Debug, Clone, Copy)]
struct Columns {
    attributes: f64,
    short: f64,
    long: f64,
}

impl Columns {
    fn at(self, member: &Member, width: f64) -> f64 {
        let (shared, limit) = match member.parameters {
            None => (self.attributes, SHORT),
            Some(_) if width <= SHORT => (self.short, SHORT),
            Some(_) => (self.long, LONG),
        };
        if width > limit { column(width) } else { shared }
    }
}

/// The columns of every class. They share them as long as none of them moves its types too far away.
fn columns(diagram: &Diagram, fonts: &Fonts) -> Vec<Columns> {
    let classes: Vec<Option<&Class>> = diagram.nodes.iter().map(|node| node.class.as_ref()).collect();
    let widths =
        |members: &[Member]| -> Vec<f64> { members.iter().filter_map(|member| typed_width(member, fonts)).collect() };
    let attributes: Vec<Vec<f64>> =
        classes.iter().map(|class| class.map_or(Vec::new(), |class| widths(&class.attributes))).collect();
    let operations: Vec<Vec<f64>> =
        classes.iter().map(|class| class.map_or(Vec::new(), |class| widths(&class.operations))).collect();
    let share = |own: &[Vec<f64>], least: f64| -> Vec<f64> {
        let place = |widths: &mut dyn Iterator<Item = f64>| widest(widths, SHORT).map_or(least, column).max(least);
        let shared = place(&mut own.iter().flatten().copied());
        let own = own.iter().map(|widths| place(&mut widths.iter().copied()));
        own.map(|own| if shared - own <= ALIGNMENT { shared } else { own }).collect()
    };
    let narrowest = MEMBERS + NARROWEST_COLUMN;
    let of_attributes = share(&attributes, narrowest);
    let of_short = share(&operations, narrowest);
    let of_long: Vec<f64> = operations
        .iter()
        .map(|widths| widest(widths.iter().copied().filter(|width| *width > SHORT), LONG).map_or(0.0, column))
        .collect();
    let relatives = |node: NodeId| {
        let ends = diagram.edges().filter(|edge| edge.points_with(Tip::Triangle)).filter_map(|edge| {
            match (edge.from, edge.to) {
                (Endpoint::Node(child), Endpoint::Node(parent)) => Some((child, parent)),
                _ => None,
            }
        });
        ends.filter_map(
            move |(child, parent)| {
                if child == node { Some(parent) } else { (parent == node).then_some(child) }
            },
        )
    };
    let has_same = |a: NodeId, b: NodeId| {
        let operations = |node: NodeId| classes[node].map_or(&[][..], |class| &class.operations);
        let same = |x: &Member, y: &Member| x.name == y.name && x.parameters == y.parameters;
        operations(a).iter().any(|x| operations(b).iter().any(|y| same(x, y)))
    };
    (0..classes.len())
        .map(|node| {
            let has_short = operations[node].iter().any(|width| *width <= SHORT);
            let short = of_short[node].max(of_attributes[node]);
            let own = of_attributes[node];
            // One column for the attributes and the operations when they are close enough.
            let attributes = if has_short && short - own <= ALIGNMENT { short } else { own };
            // An operation and the one it replaces are written the same way.
            let related = relatives(node).filter(|&other| has_same(node, other)).map(|other| of_long[other]);
            let long = related.fold(of_long[node], f64::max);
            Columns { attributes, short, long }
        })
        .collect()
}

impl Row {
    fn new(member: &Member, columns: Columns, limit: f64, fonts: &Fonts) -> Self {
        let parts = left_part(member);
        let kind = member.kind.as_ref().map(|kind| piece(kind, TEXT, true));
        let left = width(&parts, fonts);
        let whole = Line { x: MEMBERS, pieces: parts.iter().flatten().cloned().collect() };
        let typed = kind.clone().map(|kind| Line { x: columns.at(member, left), pieces: vec![kind] });
        let row = |lines: Vec<Line>, kind: Option<Line>| Row { sign: member.visibility, lines, kind };
        if typed.as_ref().unwrap_or(&whole).right(fonts) <= limit && whole.right(fonts) <= limit {
            return row(vec![whole], typed);
        }
        let mut lines = vec![Line::new(MEMBERS)];
        for part in parts {
            let last = lines.last_mut().expect("there is always a line");
            // The space after a comma can hang over the end of the line.
            let trimmed: Vec<Piece> =
                part.iter().map(|p| Piece { text: p.text.trim_end().to_owned(), ..p.clone() }).collect();
            if !last.pieces.is_empty() && last.right(fonts) + width(&[trimmed], fonts) > limit {
                lines.push(Line::new(CONTINUED));
            }
            lines.last_mut().expect("there is always a line").pieces.extend(part);
        }
        for line in &mut lines {
            if let Some(piece) = line.pieces.last_mut() {
                piece.text.truncate(piece.text.trim_end().len());
            }
        }
        if let Some(kind) = kind {
            let last = lines.last().expect("there is always a line");
            let beside = Line { x: ceil8(last.right(fonts) + COLUMN_GAP), pieces: vec![kind.clone()] };
            if beside.right(fonts) <= limit {
                return row(lines, Some(beside));
            }
            lines.push(Line { x: CONTINUED, pieces: vec![kind] });
        }
        row(lines, None)
    }

    fn literal(text: &str) -> Self {
        Self { sign: None, lines: vec![Line { x: PADDING, pieces: vec![piece(text, TEXT, false)] }], kind: None }
    }

    fn right(&self, fonts: &Fonts) -> f64 {
        self.lines.iter().chain(&self.kind).map(|line| line.right(fonts)).fold(0.0, f64::max)
    }

    fn height(&self) -> f64 {
        TEXT.line_height + CONTINUATION * (self.lines.len() - 1) as f64
    }
}

impl Body {
    /// No line goes past `limit`, except for what cannot be cut.
    fn new(class: &Class, columns: Columns, limit: f64, fonts: &Fonts) -> Self {
        let literals: Vec<Row> = class.literals.iter().map(|literal| Row::literal(literal)).collect();
        let rows = |members: &[Member]| -> Vec<Row> {
            members.iter().map(|member| Row::new(member, columns, limit, fonts)).collect()
        };
        let compartments = [literals, rows(&class.attributes), rows(&class.operations)];
        Self { compartments: compartments.into_iter().filter(|rows| !rows.is_empty()).collect() }
    }

    fn right(&self, fonts: &Fonts) -> f64 {
        self.compartments.iter().flatten().map(|row| row.right(fonts)).fold(0.0, f64::max)
    }
}

fn height(rows: &[Row]) -> f64 {
    2.0 * BODY_PADDING + rows.iter().map(Row::height).sum::<f64>()
}

fn header_height(class: &Class, lines: usize) -> f64 {
    let stereotype = if class.stereotype.is_some() { STEREOTYPE_HEIGHT } else { 0.0 };
    HEADER + stereotype + NAME.line_height * (lines - 1) as f64
}

fn stereotype(class: &Class) -> Option<String> {
    class.stereotype.map(|word| format!("«{word}»"))
}

fn name_style(class: &Class) -> Style {
    if class.is_abstract { ABSTRACT_NAME } else { NAME }
}

/// Measures the classes, whose columns depend on each other.
pub fn settle(diagram: &Diagram, contents: &mut [Content], fonts: &Fonts) {
    let columns = columns(diagram, fonts);
    for ((node, content), columns) in diagram.nodes.iter().zip(contents).zip(columns) {
        let Some(class) = &node.class else { continue };
        let style = name_style(class);
        let name = fonts.wrap(&node.title, style, WIDEST - 2.0 * PADDING);
        let word = stereotype(class).map_or(0.0, |word| fonts.width(&word, STEREOTYPE));
        let header = fonts.widest(&name, style).max(word) + 2.0 * PADDING;
        let body = Body::new(class, columns, header.max(WIDEST) - PADDING, fonts);
        let width = header.max(body.right(fonts) + PADDING);
        let height = header_height(class, name.len()) + body.compartments.iter().map(|rows| height(rows)).sum::<f64>();
        content.size = Size { width: 2.0 * ceil8(width.max(NARROWEST) / 2.0), height };
        content.name = name;
        content.body = body;
    }
}

/// Paints a class in `rect`, its outline.
pub fn draw(canvas: &mut Canvas, node: &Node, class: &Class, rect: Rect, content: &Content) {
    let theme = canvas.theme;
    let paint = Paint::of(node, theme);
    let band = if node.highlighted { paint.fill } else { &theme.shape };
    let outline = Some((paint.line, OUTLINE_WIDTH));
    let Rect { x, y, width, .. } = rect;
    let Body { compartments } = &content.body;
    let low = y + header_height(class, content.name.len());
    if compartments.is_empty() {
        canvas.rect(rect, RADIUS, band, outline);
    } else {
        canvas.rect(rect, RADIUS, &theme.surface, None);
        let (right, r) = (rect.right(), num(RADIUS));
        let [left, low_, top, right_] = [x, low, y, right].map(num);
        let (after, before, under) = (num(x + RADIUS), num(right - RADIUS), num(y + RADIUS));
        let header = format!(
            "M{left} {low_}V{under}A{r} {r} 0 0 1 {after} {top}H{before}A{r} {r} 0 0 1 {right_} {under}V{low_}Z"
        );
        canvas.path(&header, band, None);
        canvas.path(&format!("M{left} {low_}H{right_}"), "none", outline);
    }
    let mut top = low;
    for (index, rows) in compartments.iter().enumerate() {
        if index > 0 {
            let inset = OUTLINE_WIDTH / 2.0;
            let line = (Point::new(x + inset, top), Point::new(x + width - inset, top));
            canvas.gap(line.0, line.1, &theme.frame, OUTLINE_WIDTH);
        }
        let mut baseline = top + BODY_PADDING + 23.0;
        for row in rows {
            draw_row(canvas, row, Point::new(x, baseline), theme);
            baseline += row.height();
        }
        top += height(rows);
    }
    if !compartments.is_empty() {
        canvas.rect(rect, RADIUS, "none", outline);
    }
    // A header alone stands in the middle of a box that its links made taller.
    let mut at = Point::new(x + PADDING, y + if compartments.is_empty() { (rect.bottom() - low) / 2.0 } else { 0.0 });
    if let Some(word) = stereotype(class) {
        canvas.text(&word, Point::new(at.x, at.y + 30.0), STEREOTYPE, paint.description, Anchor::Start);
        at.y += 23.0;
    }
    at.y += 36.0;
    canvas.lines(&content.name, at, name_style(class), paint.name, Anchor::Start);
}

fn draw_row(canvas: &mut Canvas, row: &Row, at: Point, theme: &Theme) {
    if let Some(sign) = row.sign {
        let sign = if sign == '-' { '\u{2212}' } else { sign };
        canvas.text(&sign.to_string(), Point::new(at.x + SIGNS, at.y), SIGN, &theme.symbol, Anchor::Middle);
    }
    let mut write = |line: &Line, y: f64| {
        let run = |Piece { text, style, is_type }: &Piece| Run {
            text: text.clone(),
            style: *style,
            color: if *is_type { &theme.secondary } else { &theme.ink },
        };
        let runs: Vec<Run> = line.pieces.iter().map(run).collect();
        canvas.runs(&runs, Point::new(at.x + line.x, y));
    };
    let mut y = at.y;
    for line in &row.lines {
        write(line, y);
        y += CONTINUATION;
    }
    if let Some(kind) = &row.kind {
        write(kind, y - CONTINUATION);
    }
}
