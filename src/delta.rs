//! Two versions of a diagram in one drawing: what is added, removed and changed, and what stays.
//!
//! A change is a sign before it is a colour: a plus, a minus or a tilde, and a line through the name of what
//! goes away. What stays the same steps back.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::geometry::{Point, Rect, Size};
use crate::model::{Change, Diagram, Edge, Endpoint, Node, NodeId, Role};
use crate::shapes::{Content, LID, Paint, is_frameless};
use crate::svg::{Anchor, Canvas, LINK_WIDTH, OUTLINE_WIDTH, num};
use crate::text::{Fonts, NAME, Style, label_height};
use crate::theme::Theme;

/// Radius of a sign on an element, before the title of a group, and before a label.
const BADGE: f64 = 13.0;
pub const TITLE_SIGN: f64 = 11.0;
const LABEL_SIGN: f64 = 10.0;
/// Space between a sign and its text.
const SIGN_GAP: f64 = 7.0;
/// From the top right corner of an element to the middle of its sign.
const BADGE_INSET: f64 = 9.0;
/// Room for the arrowhead of a dashed link and three whole dashes.
pub const SHORTEST_LINK: f64 = 56.0;
/// Space between a corner and the closest link, whose arrowhead stays clear of the sign.
pub const CORNER: f64 = 40.0;
/// The ring that separates a sign from the outline underneath.
const RING: f64 = 3.0;
const ROW_RADIUS: f64 = 6.0;
const STRONG_OUTLINE: f64 = 2.25;
const QUIET_LINK: f64 = 2.25;
/// Narrowest element without an outline, whose sign stands beside its icon.
const NARROWEST: f64 = 104.0;
/// Middle of the lower case letters above the baseline, as a share of the size of the text.
const STRIKE_HEIGHT: f64 = 0.29;
/// Width of the line that crosses out a name, then a smaller text, as a share of the size of the text.
const STRIKE: f64 = 0.09;
const SMALL_STRIKE: f64 = 0.06;

/// Refuses what could be true of neither version. `header` is where the source says what it compares.
pub fn check(diagram: &Diagram, header: Span) -> Result<()> {
    let elements = diagram.nodes.iter().map(|node| (&node.name, node.change, node.parent, node.span));
    let groups = diagram.groups.iter().map(|group| (&group.name, group.change, group.parent, group.span));
    for (name, change, parent, span) in groups.chain(elements) {
        let Some(group) = parent.map(|group| &diagram.groups[group]) else { continue };
        match (group.change, change) {
            (Some(Change::Removed), change) if change != Some(Change::Removed) => {
                return Err(Diagnostic::at(span, format!("`{name}` stays in `{}`, which is removed", group.name))
                    .help("add `[removed]` to it, or declare it where it stands in the new version"));
            }
            (Some(Change::Added), Some(Change::Removed)) => {
                return Err(Diagnostic::at(span, format!("`{name}` is removed from `{}`, which is added", group.name))
                    .help("declare it where it stood in the old version"));
            }
            _ => {}
        }
    }
    for node in &diagram.nodes {
        let Some(field) = node.fields.iter().find(|field| field.change.is_some()) else { continue };
        if let Some(change @ (Change::Added | Change::Removed)) = node.change {
            let message = format!("`{}` is {} with all its fields", node.name, change.name());
            return Err(Diagnostic::at(field.span, message).help("keep the change of the table, and remove this one"));
        }
    }
    let edges: Vec<&Edge> = links(diagram).collect();
    for (index, edge) in edges.iter().enumerate() {
        check_link(diagram, edge)?;
        let is_same = |other: &&&Edge| {
            let content =
                |edge: &Edge| (edge.from, edge.to, edge.dashed, edge.both_ways, edge.relation, edge.label.clone());
            other.change != edge.change && content(other) == content(edge)
        };
        let before = if diagram.kind.grammar.is_ordered { &[] } else { &edges[..index] };
        if let Some(other) = before.iter().find(is_same) {
            return Err(Diagnostic::at(edge.span, format!("line {} already draws this link", other.span.line))
                .help("write it once, or give each version its own label"));
        }
    }
    let changes = (diagram.nodes.iter().map(|node| node.change))
        .chain(diagram.groups.iter().map(|group| group.change))
        .chain(diagram.nodes.iter().flat_map(|node| &node.fields).map(|field| field.change))
        .chain(edges.iter().map(|edge| edge.change));
    if changes.flatten().next().is_none() {
        return Err(Diagnostic::at(header, "nothing changes in this diagram")
            .help("give `[added]`, `[removed]` or `[changed]` to an element or a link, or remove `delta`"));
    }
    Ok(())
}

fn links(diagram: &Diagram) -> impl Iterator<Item = &Edge> {
    diagram.edges().chain(diagram.own_links())
}

/// A link lives as long as both of its ends.
fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    let ends = [edge.from, edge.to].map(|end| match end {
        Endpoint::Node(node) => (&diagram.nodes[node].name, diagram.nodes[node].change),
        Endpoint::Group(group) => (&diagram.groups[group].name, diagram.groups[group].change),
    });
    let end = |change: Change| ends.iter().find(|end| end.1 == Some(change)).map(|end| end.0);
    let imposed = match (end(Change::Added), end(Change::Removed)) {
        (Some(added), Some(removed)) => {
            return Err(Diagnostic::at(edge.span, format!("`{added}` is added and `{removed}` is removed"))
                .help("they never exist in the same version, so nothing can link them"));
        }
        (Some(name), None) => (name, Change::Added),
        (None, Some(name)) => (name, Change::Removed),
        (None, None) => return Ok(()),
    };
    let (name, change) = (imposed.0, imposed.1.name());
    if edge.change == Some(imposed.1) {
        return Ok(());
    }
    Err(Diagnostic::at(edge.span, format!("`{name}` is {change}, and this link is not"))
        .help(format!("add `[{change}]` to it")))
}

/// What is said to change without a word about how.
pub fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    let is_silent = |node: &&Node| node.description.is_none() && node.fields.iter().all(|field| field.change.is_none());
    let elements = diagram.nodes.iter().filter(is_silent);
    let links = links(diagram).filter(|edge| edge.label.is_none()).map(|edge| (edge.change, edge.span));
    let warning = |span: Span, help: &str| {
        Diagnostic::at(span, "nothing tells the reader what changes here").warning().help(help)
    };
    let changed = |&(change, _): &(Option<Change>, Span)| change == Some(Change::Changed);
    let help = |node: &Node| match node.fields.is_empty() {
        true => "say it in a description: `[description: \"PostgreSQL 14 to 17\"]`",
        false => "give `[added]`, `[removed]` or `[changed]` to the fields that differ",
    };
    elements
        .filter(|node| changed(&(node.change, node.span)))
        .map(|node| warning(node.span, help(node)))
        .chain(links.filter(changed).map(|(_, span)| warning(span, "say it in the label: `\"HTTP to gRPC\"`")))
        .collect()
}

/// Pairs of a removed element and an added one that takes over one of its links.
pub fn replacements(diagram: &Diagram) -> Vec<(NodeId, NodeId)> {
    let links = |wanted: Change| {
        let ends = |edge: &Edge| match (edge.from, edge.to) {
            (Endpoint::Node(from), Endpoint::Node(to)) if edge.change == Some(wanted) => Some((from, to)),
            _ => None,
        };
        diagram.edges().filter_map(ends).collect::<Vec<_>>()
    };
    let is = |node: NodeId, change: Change| diagram.nodes[node].change == Some(change);
    let mut pairs = Vec::new();
    for (from, to) in links(Change::Removed) {
        for &(new_from, new_to) in &links(Change::Added) {
            let (old, new) = if from == new_from { (to, new_to) } else { (from, new_from) };
            let is_shared = from == new_from || to == new_to;
            if is_shared && is(old, Change::Removed) && is(new, Change::Added) && !pairs.contains(&(old, new)) {
                pairs.push((old, new));
            }
        }
    }
    pairs
}

/// Leaves room for the sign of an element without an outline.
pub fn settle(diagram: &Diagram, contents: &mut [Content]) {
    for (node, content) in diagram.nodes.iter().zip(contents) {
        if node.change.is_some() && is_frameless(node) {
            content.size.width = content.size.width.max(NARROWEST);
        }
    }
}

/// The size of a label and of the sign ahead of it. A link that changes has a sign even without a text.
pub fn label_size(edge: &Edge, lines: &[String], style: Style, fonts: &Fonts) -> Option<Size> {
    let text = (!lines.is_empty()).then(|| fonts.widest(lines, style));
    let width = match (edge.change, text) {
        (Some(_), text) => text.map_or(2.0 * LABEL_SIGN, |text| sign_room(LABEL_SIGN) + text),
        (None, text) => text?,
    };
    Some(Size { width, height: label_height(lines.len()).max(2.0 * LABEL_SIGN) })
}

/// What the title of a group needs ahead of it.
pub fn title_offset(change: Option<Change>) -> f64 {
    if change.is_some() { sign_room(TITLE_SIGN) } else { 0.0 }
}

/// What the label of a link needs ahead of it.
pub fn label_offset(change: Option<Change>) -> f64 {
    if change.is_some() { sign_room(LABEL_SIGN) } else { 0.0 }
}

fn sign_room(radius: f64) -> f64 {
    2.0 * radius + SIGN_GAP
}

pub fn color(change: Change, theme: &Theme) -> &str {
    match change {
        Change::Added => &theme.added,
        Change::Removed => &theme.removed,
        Change::Changed => &theme.changed,
    }
}

/// The colours of an element. What goes away is an empty outline.
pub fn paint<'t>(node: &Node, theme: &'t Theme) -> Paint<'t> {
    let usual = Paint::of(node, theme);
    if node.highlighted {
        return usual;
    }
    // An official icon keeps its own colours: this one only tells whether the background is dark.
    let is_official = node.icon.as_ref().is_some_and(|icon| icon.starts_with("aws/"));
    let symbol = |color: &'t str| if is_official { usual.symbol } else { color };
    let Some(change) = node.change else {
        return Paint {
            line: &theme.unchanged,
            seam: &theme.unchanged,
            name: &theme.secondary,
            symbol: symbol(&theme.unchanged),
            ..usual
        };
    };
    let fill = match change {
        Change::Added => &theme.added_fill,
        Change::Removed => "none",
        Change::Changed => &theme.changed_fill,
    };
    let line = color(change, theme);
    Paint { fill, line, seam: line, symbol: symbol(line), width: STRONG_OUTLINE, ..usual }
}

/// The colour and the width of a link.
pub fn link_stroke(edge: &Edge, theme: &Theme) -> (String, f64) {
    match edge.change {
        Some(change) => (color(change, theme).to_owned(), LINK_WIDTH),
        None => (theme.unchanged.clone(), QUIET_LINK),
    }
}

/// The colour and the width of the frame of a group.
pub fn frame_stroke(change: Change, theme: &Theme) -> (&str, f64) {
    (color(change, theme), OUTLINE_WIDTH)
}

/// The colour of a disc, which has no sign of its own: the one of its transitions when they all change the same way.
pub fn disc_color<'t>(diagram: &Diagram, disc: NodeId, theme: &'t Theme) -> &'t str {
    let is_end = |edge: &&Edge| [edge.from, edge.to].contains(&Endpoint::Node(disc));
    let mut changes = diagram.edges().filter(is_end).map(|edge| edge.change);
    match changes.next().flatten() {
        Some(change) if changes.all(|other| other == Some(change)) => color(change, theme),
        _ => &theme.unchanged,
    }
}

/// Where the sign of an element stands on its outline.
fn corner(node: &Node, rect: Rect) -> Point {
    match node.role {
        Role::Decision => Point::new(rect.x + 0.75 * rect.width, rect.y + 0.25 * rect.height),
        Role::Event => {
            let radius = rect.height / 2.0;
            let away = radius * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
            Point::new(rect.right() - away, rect.y + away)
        }
        Role::Store => Point::new(rect.right() - BADGE_INSET, rect.y + LID),
        _ => Point::new(rect.right() - BADGE_INSET, rect.y + BADGE_INSET),
    }
}

/// The sign of an element: on its top right corner, or beside its `icon` when it has no outline.
pub fn draw_badge(canvas: &mut Canvas, node: &Node, rect: Rect, icon: Option<Rect>, backdrop: &str) {
    let Some(change) = node.change else { return };
    let center = match icon {
        Some(icon) => Point::new(icon.right() + BADGE, icon.y + BADGE / 2.0),
        None => corner(node, rect),
    };
    let ring = Rect::centered(center, 2.0 * (BADGE + RING), 2.0 * (BADGE + RING));
    canvas.rect(ring, BADGE + RING, backdrop, None);
    draw_sign(canvas, change, center, BADGE);
}

/// The colour of a field that changes, over its row, and its sign at `start`, on the left.
pub fn draw_row(canvas: &mut Canvas, change: Change, row: Rect, start: Point) {
    let theme = canvas.theme;
    let fill = match change {
        Change::Added => Some(&theme.added_fill),
        Change::Removed => None,
        Change::Changed => Some(&theme.changed_fill),
    };
    if let Some(fill) = fill {
        canvas.rect(row, ROW_RADIUS, fill, None);
    }
    draw_sign(canvas, change, Point::new(start.x + LABEL_SIGN, start.y), LABEL_SIGN);
}

/// A plus, a minus or a tilde in a disc.
pub fn draw_sign(canvas: &mut Canvas, change: Change, center: Point, radius: f64) {
    let theme = canvas.theme;
    canvas.rect(Rect::centered(center, 2.0 * radius, 2.0 * radius), radius, color(change, theme), None);
    let at = |x: f64, y: f64| format!("{} {}", num(center.x + x * radius), num(center.y + y * radius));
    let minus = format!("M{}L{}", at(-0.5, 0.0), at(0.5, 0.0));
    let sign = match change {
        Change::Added => format!("{minus}M{}L{}", at(0.0, -0.5), at(0.0, 0.5)),
        Change::Removed => minus,
        Change::Changed => format!("M{}C{} {} {}", at(-0.52, 0.18), at(-0.2, -0.62), at(0.2, 0.62), at(0.52, -0.18)),
    };
    canvas.path(&sign, "none", Some((&theme.canvas, (radius * 0.2).max(2.25))));
}

/// Draws the sign of a link, and returns what it leaves of `area` for the label.
pub fn draw_label_sign(canvas: &mut Canvas, edge: &Edge, area: Rect) -> Rect {
    let Some(change) = edge.change else { return area };
    draw_sign(canvas, change, Point::new(area.x + LABEL_SIGN, area.center().y), LABEL_SIGN);
    let start = label_offset(edge.change);
    Rect { x: area.x + start, width: area.width - start, ..area }
}

/// Writes the label of a link after its sign, in the middle of `area`.
pub fn draw_label(canvas: &mut Canvas, edge: &Edge, lines: &[String], area: Rect, style: Style) {
    let above = style.line_height * lines.len().saturating_sub(1) as f64 / 2.0;
    write_label(canvas, edge, lines, Point::new(area.x, area.center().y - above + 0.36 * style.size), style);
}

/// Writes the label of a link after its sign, from `start` on the baseline of its first line.
pub fn write_label(canvas: &mut Canvas, edge: &Edge, lines: &[String], start: Point, style: Style) {
    if let Some(change) = edge.change {
        draw_sign(canvas, change, Point::new(start.x + LABEL_SIGN, start.y - 0.36 * style.size), LABEL_SIGN);
    }
    for (row, line) in lines.iter().enumerate() {
        let at = Point::new(start.x + label_offset(edge.change), start.y + style.line_height * row as f64);
        write(canvas, line, edge.change, at, style);
    }
}

/// Writes a text that changes, from `at` on the baseline.
pub fn write(canvas: &mut Canvas, text: &str, change: Option<Change>, at: Point, style: Style) {
    let theme = canvas.theme;
    let ink = if change.is_some() { &theme.ink } else { &theme.secondary };
    if change == Some(Change::Removed) {
        strike(canvas, text, at, style, &theme.removed, Anchor::Start);
    }
    canvas.text(text, at, style, ink, Anchor::Start);
}

/// Writes the title of a group after its sign, from `at` on the baseline.
pub fn draw_title(canvas: &mut Canvas, title: &str, change: Change, at: Point, style: Style) {
    let center = Point::new(at.x + TITLE_SIGN, at.y - 0.36 * style.size);
    draw_sign(canvas, change, center, TITLE_SIGN);
    write(canvas, title, Some(change), Point::new(at.x + sign_room(TITLE_SIGN), at.y), style);
}

/// Draws the line that crosses out a text written at `at`. The text comes after, so that its letters stay whole.
pub fn strike(canvas: &mut Canvas, text: &str, at: Point, style: Style, color: &str, anchor: Anchor) {
    let width = canvas.fonts.width(text, style);
    let start = if anchor == Anchor::Middle { at.x - width / 2.0 } else { at.x };
    let y = num(at.y - STRIKE_HEIGHT * style.size);
    let line = format!("M{} {y}L{} {y}", num(start - 2.0), num(start + width + 2.0));
    canvas.path(&line, "none", Some((color, if style.size < NAME.size { SMALL_STRIKE } else { STRIKE } * style.size)));
}

/// The changes that a diagram shows, in the order of its legend.
pub fn legend(diagram: &Diagram) -> Vec<Change> {
    if !diagram.delta {
        return Vec::new();
    }
    let is_used = |change: Change| {
        diagram.nodes.iter().any(|node| node.change == Some(change))
            || diagram.groups.iter().any(|group| group.change == Some(change))
            || diagram.nodes.iter().flat_map(|node| &node.fields).any(|field| field.change == Some(change))
            || links(diagram).any(|edge| edge.change == Some(change))
    };
    Change::ALL.into_iter().map(|(_, change)| change).filter(|&change| is_used(change)).collect()
}
