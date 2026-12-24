//! Two versions of an architecture in one drawing: what is added, removed and changed, and what stays.
//!
//! A change is a sign before it is a colour: a plus, a minus or a tilde, and a line through the name of what
//! goes away. What stays the same steps back.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::geometry::{Point, Rect, Size};
use crate::model::{Change, Diagram, DiagramKind, Edge, Endpoint, Node, NodeId, Role};
use crate::shapes::{Content, LID, Paint, is_frameless};
use crate::svg::{Anchor, Canvas, LINK_WIDTH, OUTLINE_WIDTH, num};
use crate::text::{Fonts, Style};
use crate::theme::Theme;

/// Radius of a sign on an element, before the title of a group, and before a label.
const BADGE: f64 = 13.0;
const TITLE_SIGN: f64 = 11.0;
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
const STRONG_OUTLINE: f64 = 2.25;
const QUIET_LINK: f64 = 2.25;
/// Narrowest element without an outline, whose sign stands beside its icon.
const NARROWEST: f64 = 104.0;
/// Middle of the lower case letters above the baseline, as a share of the size of the text.
const STRIKE_HEIGHT: f64 = 0.29;

/// Refuses what could be true of neither version. `header` is where the source says what it compares.
pub fn check(diagram: &Diagram, header: Span) -> Result<()> {
    let elements = diagram.nodes.iter().map(|node| (&node.name, node.change, node.parent, node.span));
    let groups = diagram.groups.iter().map(|group| (&group.name, group.change, group.parent, group.span));
    for (name, change, parent, span) in groups.chain(elements) {
        let Some(group) = parent.map(|group| &diagram.groups[group]) else { continue };
        match (group.change, change) {
            (Some(Change::Removed), change) if change != Some(Change::Removed) => {
                return Err(Diagnostic::at(span, format!("`{name}` stays in `{}`, which is removed", group.name))
                    .help("end its line with `removed`, or declare it where it stands in the new version"));
            }
            (Some(Change::Added), Some(Change::Removed)) => {
                return Err(Diagnostic::at(span, format!("`{name}` is removed from `{}`, which is added", group.name))
                    .help("declare it where it stood in the old version"));
            }
            _ => {}
        }
    }
    let edges: Vec<&Edge> = diagram.edges().collect();
    for (index, edge) in edges.iter().enumerate() {
        check_link(diagram, edge)?;
        let is_same = |other: &&&Edge| {
            let content = |edge: &Edge| (edge.from, edge.to, edge.dashed, edge.both_ways, edge.label.clone());
            other.change != edge.change && content(other) == content(edge)
        };
        if let Some(other) = edges[..index].iter().find(is_same) {
            return Err(Diagnostic::at(edge.span, format!("line {} already draws this link", other.span.line))
                .help("write it once, or give each version its own label"));
        }
    }
    let changes = (diagram.nodes.iter().map(|node| node.change))
        .chain(diagram.groups.iter().map(|group| group.change))
        .chain(edges.iter().map(|edge| edge.change));
    if changes.flatten().next().is_none() {
        return Err(Diagnostic::at(header, "nothing changes in this diagram")
            .help("end a line with `added`, `removed` or `changed`, or start the source with `architecture`"));
    }
    Ok(())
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
        .help(format!("end the line with `{change}`")))
}

/// What is said to change without a word about how.
pub fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    let elements = diagram.nodes.iter().filter(|node| node.description.is_none()).map(|node| (node.change, node.span));
    let links = diagram.edges().filter(|edge| edge.label.is_none()).map(|edge| (edge.change, edge.span));
    let warning = |span: Span, help: &str| {
        Diagnostic::at(span, "nothing tells the reader what changes here").warning().help(help)
    };
    let changed = |&(change, _): &(Option<Change>, Span)| change == Some(Change::Changed);
    elements
        .filter(changed)
        .map(|(_, span)| warning(span, "say it in a description: `description \"PostgreSQL 14 to 17\"`"))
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
pub fn label_size(edge: &Edge, style: Style, fonts: &Fonts) -> Option<Size> {
    let text = edge.label.as_ref().map(|label| fonts.width(label, style));
    let width = match (edge.change, text) {
        (Some(_), text) => text.map_or(2.0 * LABEL_SIGN, |text| sign_room(LABEL_SIGN) + text),
        (None, text) => text?,
    };
    Some(Size { width, height: 2.0 * LABEL_SIGN })
}

/// What the title of a group needs ahead of it.
pub fn title_offset(change: Option<Change>) -> f64 {
    if change.is_some() { sign_room(TITLE_SIGN) } else { 0.0 }
}

fn sign_room(radius: f64) -> f64 {
    2.0 * radius + SIGN_GAP
}

fn color(change: Change, theme: &Theme) -> &str {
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

/// The sign of an element: on its top right corner, or beside its `icon` when it has no outline.
pub fn draw_badge(canvas: &mut Canvas, node: &Node, rect: Rect, icon: Option<Rect>, backdrop: &str) {
    let Some(change) = node.change else { return };
    let center = match icon.filter(|_| is_frameless(node)) {
        Some(icon) => Point::new(icon.right() + BADGE, icon.y + BADGE / 2.0),
        None => {
            let corner = if node.role == Role::Store { rect.y + LID } else { rect.y + BADGE_INSET };
            Point::new(rect.right() - BADGE_INSET, corner)
        }
    };
    let ring = Rect::centered(center, 2.0 * (BADGE + RING), 2.0 * (BADGE + RING));
    canvas.rect(ring, BADGE + RING, backdrop, None);
    draw_sign(canvas, change, center, BADGE);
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

/// Writes the label of a link after its sign, in the middle of `area`.
pub fn draw_label(canvas: &mut Canvas, edge: &Edge, area: Rect, style: Style) {
    let theme = canvas.theme;
    let start = match edge.change {
        Some(change) => {
            draw_sign(canvas, change, Point::new(area.x + LABEL_SIGN, area.center().y), LABEL_SIGN);
            sign_room(LABEL_SIGN)
        }
        None => 0.0,
    };
    let Some(label) = &edge.label else { return };
    let at = Point::new(area.x + start, area.center().y + 0.36 * style.size);
    let ink = if edge.change.is_some() { &theme.ink } else { &theme.secondary };
    if edge.change == Some(Change::Removed) {
        strike(canvas, label, at, style, &theme.removed, Anchor::Start);
    }
    canvas.text(label, at, style, ink, Anchor::Start);
}

/// Writes the title of a group after its sign, from `at` on the baseline.
pub fn draw_title(canvas: &mut Canvas, title: &str, change: Change, at: Point, style: Style) {
    let theme = canvas.theme;
    let center = Point::new(at.x + TITLE_SIGN, at.y - 0.36 * style.size);
    draw_sign(canvas, change, center, TITLE_SIGN);
    let at = Point::new(at.x + sign_room(TITLE_SIGN), at.y);
    if change == Change::Removed {
        strike(canvas, title, at, style, &theme.removed, Anchor::Start);
    }
    canvas.text(title, at, style, &theme.ink, Anchor::Start);
}

/// Draws the line that crosses out a text written at `at`. The text comes after, so that its letters stay whole.
pub fn strike(canvas: &mut Canvas, text: &str, at: Point, style: Style, color: &str, anchor: Anchor) {
    let width = canvas.fonts.width(text, style);
    let start = if anchor == Anchor::Middle { at.x - width / 2.0 } else { at.x };
    let y = num(at.y - STRIKE_HEIGHT * style.size);
    let line = format!("M{} {y}L{} {y}", num(start - 2.0), num(start + width + 2.0));
    canvas.path(&line, "none", Some((color, 0.09 * style.size)));
}

/// The changes that a diagram shows, in the order of its legend.
pub fn legend(diagram: &Diagram) -> Vec<Change> {
    if diagram.kind != DiagramKind::ArchitectureDelta {
        return Vec::new();
    }
    let is_used = |change: Change| {
        diagram.nodes.iter().any(|node| node.change == Some(change))
            || diagram.groups.iter().any(|group| group.change == Some(change))
            || diagram.edges().any(|edge| edge.change == Some(change))
    };
    Change::ALL.into_iter().map(|(_, change)| change).filter(|&change| is_used(change)).collect()
}
