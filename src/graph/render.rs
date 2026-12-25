//! Paints a laid out graph.

use super::ends::{self, Ends, Joined};
use super::{BEND_RADIUS, Drawing, Path, Trunks, lanes, outline};
use crate::classifier;
use crate::delta;
use crate::geometry::{Point, Rect, Size, crossing, length};
use crate::label;
use crate::loops;
use crate::model::{Change, Diagram, Edge, Endpoint, Node, Role};
use crate::numbers;
use crate::phases::Brackets;
use crate::pool;
use crate::shapes::{self, Content, DIAMOND_BOX, DIAMOND_CORNERS, ICON, LID, Paint, is_frameless};
use crate::svg::{Anchor, Canvas, LINK_WIDTH, Link, MARGIN, OUTLINE_WIDTH, num};
use crate::table;
use crate::text::{self, Fonts, GROUP_TITLE, LABEL, NAME, label_lines, narrow_label};
use crate::theme::Theme;

const FRAME_RADIUS: f64 = 32.0;
const FRAME_WIDTH: f64 = 1.5;
/// The icon in the corner of an AWS group.
pub const FRAME_ICON: f64 = 36.0;
/// Opening of a frame where a link goes through.
const DOORWAY: f64 = 24.0;
/// Space left on each side of a link that passes over another.
pub const BRIDGE: f64 = 8.0;
/// Height of a capital letter of a name.
const CAP_HEIGHT: f64 = 16.0;
/// Space between the bottom of an icon and the baseline of the name.
const ICON_LIFT: f64 = 30.0;
/// Empty border of an icon, as a share of its size.
const ICON_INSET: f64 = 0.12;
/// Space between the baseline of a name and the one of its description.
const DESCRIPTION_DROP: f64 = 27.0;

pub fn render(diagram: &Diagram, drawing: &Drawing, contents: &[Content], theme: &Theme, fonts: &Fonts) -> String {
    let mut canvas = Canvas::new(theme, fonts);
    let flow = lanes::flow_of(diagram, &drawing.cells);
    let brackets = flow.map(|flow| Brackets::new(diagram, &drawing.nodes, &drawing.phases, flow, fonts));
    let room = brackets.as_ref().map_or(Point::new(0.0, 0.0), |brackets| brackets.room(fonts));
    let size = Size { width: drawing.size.width + room.x, height: drawing.size.height + room.y };
    let (width, top) = canvas.header(diagram, size.width);
    let shift = Point::new(((width - size.width) / 2.0).round() + room.x, top + room.y);
    let drawing = drawing.clone().translated(shift);
    let edges: Vec<&Edge> = diagram.edges().collect();
    let is_delta = diagram.delta;
    let stroke = |edge: &Edge| {
        if is_delta { delta::link_stroke(edge, theme) } else { (theme.link.clone(), LINK_WIDTH) }
    };

    if let (Some(flow), Some(brackets)) = (flow, brackets) {
        brackets.draw(&mut canvas, shift);
        pool::draw_lanes(&mut canvas, &drawing.groups, drawing.lane_header, flow);
    }
    let has_lanes = diagram.kind.traits.lanes;
    for (group, frame) in drawing.groups.iter().enumerate().filter(|_| !has_lanes) {
        match diagram.groups[group].frame {
            Some(preset) => {
                let usual = preset.color.unwrap_or(&theme.ink);
                let color = diagram.groups[group].change.map_or(usual, |change| delta::color(change, theme));
                canvas.frame(*frame, color, preset.stroke);
            }
            None => {
                let fill = theme.group(diagram.group_depth(group));
                let usual = (theme.frame.as_str(), FRAME_WIDTH);
                let stroke = diagram.groups[group].change.map_or(usual, |change| delta::frame_stroke(change, theme));
                canvas.rect(*frame, FRAME_RADIUS, fill, Some(stroke));
            }
        }
    }
    let backdrop = |point: Point| -> &str {
        // The preset frames of a group have no fill.
        let is_filled = |group: usize| diagram.groups[group].frame.is_none();
        let mut around =
            drawing.groups.iter().enumerate().filter(|(group, frame)| is_filled(*group) && frame.contains(point));
        // Nested groups come after the group that holds them.
        around.next_back().map_or(&theme.canvas, |(group, _)| theme.group(diagram.group_depth(group)))
    };
    open_doorways(&mut canvas, &drawing, &backdrop);

    // The straightest links are painted last and pass over the others.
    let has_trunks = diagram.kind.traits.trunk.is_some();
    let mut order: Vec<usize> = (0..edges.len()).filter(|_| !has_trunks).collect();
    order.sort_by_key(|&link| (std::cmp::Reverse(winding(&drawing.links[link])), std::cmp::Reverse(link)));
    for (rank, &link) in order.iter().enumerate() {
        for &under in &order[..rank] {
            bridge(&mut canvas, drawing.links[link].points(), drawing.links[under].points(), &backdrop);
        }
        let edge = edges[link];
        let (color, line) = stroke(edge);
        match &drawing.links[link] {
            Path::Angular(corners) => {
                canvas.link_in(&Link::angular(corners, BEND_RADIUS, edge.dashed, edge.both_ways), &color, line);
            }
            Path::Curve(points) => {
                canvas.link_in(&Link::curve(points, edge.dashed, edge.both_ways), &color, line);
            }
            Path::Relation(corners) => {
                let relation = edge.relation.expect("entities are only joined by relations");
                table::draw_relation(&mut canvas, relation, corners, BEND_RADIUS, backdrop, (&color, line));
            }
        }
    }

    if has_trunks {
        paint_joined(&mut canvas, diagram, &drawing, &backdrop);
    }

    for (id, (node, (rect, content))) in diagram.nodes.iter().zip(drawing.nodes.iter().zip(contents)).enumerate() {
        let rect = &rect.inflate(-table::halo(node));
        let behind = backdrop(Point::new(rect.right(), rect.y));
        if let Some((edge, relation)) = node.own_relation.as_ref().and_then(|edge| Some((edge, edge.relation?))) {
            let (color, line) = stroke(edge);
            table::draw_loop(&mut canvas, relation, *rect, behind, (&color, line));
        }
        if node.role.is_disc() {
            let ink = if is_delta { delta::disc_color(diagram, id, theme) } else { &theme.link };
            loops::draw_disc(&mut canvas, node.role, *rect, ink);
            continue;
        }
        if table::is_table(node) {
            table::draw(&mut canvas, diagram, node, *rect);
            delta::draw_badge(&mut canvas, node, *rect, None, behind);
            continue;
        }
        if let Some(class) = &node.class {
            classifier::draw(&mut canvas, node, class, *rect, content);
            continue;
        }
        let paint = if is_delta { delta::paint(node, theme) } else { Paint::of(node, theme) };
        shape(&mut canvas, node, *rect, &paint);
        if is_final(diagram, node) {
            let inner = rect.inflate(-6.0);
            let color = if node.highlighted { &theme.on_accent } else { paint.line };
            canvas.rect(inner, inner.height / 2.0, "none", Some((color, OUTLINE_WIDTH)));
        }
        let icon = text(&mut canvas, node, *rect, content, &paint);
        let beside = icon.filter(|_| is_frameless(node) || node.role == Role::Icon);
        delta::draw_badge(&mut canvas, node, *rect, beside, behind);
        if let Some(number) = node.number {
            numbers::draw_on_corner(&mut canvas, number, *rect, behind);
        }
    }
    if let Some(flow) = flow {
        pool::draw_titles(&mut canvas, &diagram.groups, &drawing.titles, flow);
    }
    for (group, area) in diagram.groups.iter().zip(&drawing.titles).filter(|_| !has_lanes) {
        let Some(preset) = group.frame else {
            let at = Point::new(area.x, area.bottom() - 7.0);
            match group.change {
                Some(change) => delta::draw_title(&mut canvas, &group.title, change, at, GROUP_TITLE),
                None => canvas.text(&group.title, at, GROUP_TITLE, &theme.symbol, Anchor::Start),
            }
            continue;
        };
        let mut at = Point::new(area.x + 16.0, area.bottom() - 11.0);
        if let Some(icon) = preset.icon {
            canvas.icon(icon, Point::new(area.x + FRAME_ICON / 2.0, area.y + FRAME_ICON / 2.0), FRAME_ICON, &theme.ink);
            at.x = area.x + FRAME_ICON + 12.0;
        }
        match group.change {
            Some(change) => delta::draw_title(&mut canvas, &group.title, change, at, GROUP_TITLE),
            None => canvas.text(&group.title, at, GROUP_TITLE, &theme.ink, Anchor::Start),
        }
    }
    let texts = Ends::new(diagram, fonts);
    for (link, (edge, path)) in edges.iter().zip(&drawing.links).enumerate() {
        ends::write(&mut canvas, &texts, link, edge, path.points());
    }
    let upstream: Vec<bool> = (0..edges.len()).map(|link| reads_upstream(&drawing, link)).collect();
    let style = if is_delta { text::label(diagram.crowding()) } else { LABEL };
    let limit = diagram.kind.traits.label_limit;
    let ink = if is_delta { &theme.secondary } else { &theme.ink };
    for (link, (edge, area)) in edges.iter().zip(&drawing.labels).enumerate() {
        let Some(area) = *area else { continue };
        let (from, to) = nearest_run(drawing.links[link].points(), area);
        if edge.relation.is_some() {
            // Two relations between the same entities both say how they read as soon as one has to.
            let ends = |edge: &Edge| [edge.from, edge.to];
            let is_parallel = |other: &Edge| ends(other).iter().all(|end| ends(edge).contains(end));
            let is_marked = (0..edges.len()).any(|other| upstream[other] && is_parallel(edges[other]));
            table::draw_label(&mut canvas, edge, area, (from, to), is_marked, (style, &stroke(edge).0));
            continue;
        }
        let label = edge.label.as_deref().unwrap_or_default();
        let wide = if label.is_empty() { Vec::new() } else { label_lines(label, limit, fonts) };
        // A label that changes is a little taller than its text.
        let is_narrow = area.height > label::height(edge, wide.len()) + 2.0;
        let lines = narrow_label(label, limit, fonts).filter(|_| is_narrow).unwrap_or(wide);
        if is_delta || edge.number.is_some() {
            label::draw(&mut canvas, edge, &lines, area, style, ink);
            continue;
        }
        let size = Size { width: (from.x - to.x).abs(), height: (from.y - to.y).abs() };
        write_label(&mut canvas, &lines, area, Rect::centered(from.lerp(to, 0.5), size.width, size.height));
    }
    for (own, edge) in drawing.loops.iter().zip(diagram.nodes.iter().flat_map(|node| &node.loops)) {
        let (color, width) = stroke(edge);
        own.draw(&mut canvas, (&color, width));
        let lines = label_lines(edge.label.as_deref().unwrap_or_default(), limit, fonts);
        let [line, label] = own.areas();
        if is_delta {
            label::draw(&mut canvas, edge, &lines, label, style, ink);
        } else {
            write_label(&mut canvas, &lines, label, line);
        }
    }
    canvas.finish(diagram, Size { width, height: top + size.height + MARGIN })
}

/// Several lines start from the link when they stand on one side of it, and are centred above or below it.
fn write_label(canvas: &mut Canvas, lines: &[String], area: Rect, link: Rect) {
    for (i, line) in lines.iter().enumerate() {
        let baseline = area.bottom() - 5.0 - LABEL.line_height * (lines.len() - 1 - i) as f64;
        let (x, anchor) = if lines.len() == 1 || (area.x < link.right() && link.x < area.right()) {
            (area.x + area.width / 2.0, Anchor::Middle)
        } else if link.x < area.x {
            (area.x, Anchor::Start)
        } else {
            (area.right() - canvas.fonts.width(line, LABEL), Anchor::Start)
        };
        canvas.text(line, Point::new(x, baseline), LABEL, &canvas.theme.ink, anchor);
    }
}

/// The straight part of a link that its label stands next to.
fn nearest_run(points: &[Point], label: Rect) -> (Point, Point) {
    let label = label.center();
    let distance = |run: &[Point]| {
        let clamp = |value: f64, a: f64, b: f64| value.clamp(a.min(b), a.max(b));
        Point::new(clamp(label.x, run[0].x, run[1].x), clamp(label.y, run[0].y, run[1].y)).distance(label)
    };
    let run = points.windows(2).min_by(|a, b| distance(a).total_cmp(&distance(b)));
    run.map(|run| (run[0], run[1])).expect("a link has two ends")
}

/// Whether the label of a link reads leftward or upward, against the habit of the reader.
fn reads_upstream(drawing: &Drawing, link: usize) -> bool {
    let Some(label) = drawing.labels[link] else { return false };
    let (from, to) = nearest_run(drawing.links[link].points(), label);
    to.x < from.x - 1.0 || to.y < from.y - 1.0
}

/// How far a link is from a straight line, in whole units so that ties fall back to source order.
fn winding(path: &Path) -> i64 {
    let points = path.points();
    let direct = points[0].distance(points[points.len() - 1]);
    (length(points) - direct).round() as i64
}

fn meetings<'a>(a: &'a [Point], b: &'a [Point]) -> impl Iterator<Item = (Point, Point)> + 'a {
    a.windows(2).flat_map(move |s| {
        b.windows(2).filter_map(move |t| {
            let point = crossing((s[0], s[1]), (t[0], t[1]))?;
            let length = s[0].distance(s[1]);
            Some((point, Point::new((s[1].x - s[0].x) / length, (s[1].y - s[0].y) / length)))
        })
    })
}

/// Opens each frame where a link crosses it.
fn open_doorways<'t>(canvas: &mut Canvas, drawing: &Drawing, backdrop: &impl Fn(Point) -> &'t str) {
    for path in &drawing.links {
        for frame in &drawing.groups {
            for (point, _) in meetings(path.points(), &outline(*frame)) {
                let upright = (point.x - frame.x).abs() < 0.5 || (point.x - frame.right()).abs() < 0.5;
                let (dx, dy) = if upright { (0.0, DOORWAY / 2.0) } else { (DOORWAY / 2.0, 0.0) };
                let outside = Point::new(
                    if upright { point.x + 2.0 * (point.x - frame.center().x).signum() } else { point.x },
                    if upright { point.y } else { point.y + 2.0 * (point.y - frame.center().y).signum() },
                );
                let (a, b) = (Point::new(point.x - dx, point.y - dy), Point::new(point.x + dx, point.y + dy));
                canvas.gap(a, b, backdrop(outside), 3.0);
            }
        }
    }
}

/// Draws the links that can merge. A trunk is painted at once and never interrupted by a single link.
fn paint_joined<'t>(canvas: &mut Canvas, diagram: &Diagram, drawing: &Drawing, backdrop: &impl Fn(Point) -> &'t str) {
    let trunks = Trunks::new(diagram);
    let edges: Vec<&Edge> = diagram.edges().collect();
    let first = |link: usize| trunks.of(link).unwrap_or(link);
    let mut order: Vec<usize> = (0..edges.len()).filter(|&link| first(link) == link).collect();
    order.sort_by_key(|&link| {
        (trunks.of(link).is_some(), !edges[link].dashed, std::cmp::Reverse(winding(&drawing.links[link])))
    });
    let stroke = (canvas.theme.link.as_str(), LINK_WIDTH);
    let joined: Vec<Joined> = order
        .into_iter()
        .map(|link| {
            let branches = (0..edges.len()).filter(|&other| first(other) == link);
            Joined::new(branches.map(|branch| (edges[branch], drawing.links[branch].points())))
        })
        .collect();
    let lines: Vec<Vec<Vec<Point>>> = joined.iter().map(Joined::drawn).collect();
    for (at, own) in joined.iter().enumerate() {
        let over: Vec<&Vec<Point>> = lines[at + 1..].iter().flatten().collect();
        // Where each piece goes under another link, from its start.
        let crossed = |under: &Vec<Point>| -> Vec<f64> {
            let distance = |(run, over): (usize, &Vec<Point>)| {
                let points = meetings(&under[run..run + 2], over).map(|(point, _)| point);
                points.map(|point| length(&under[..=run]) + under[run].distance(point)).collect::<Vec<_>>()
            };
            let runs = (0..under.len() - 1).flat_map(|run| over.iter().map(move |over| (run, *over)));
            runs.flat_map(distance).collect()
        };
        let cuts = lines[at].iter().map(crossed).collect();
        own.draw(canvas, cuts, backdrop, stroke);
    }
}

/// Interrupts the link underneath on both sides of a crossing.
fn bridge<'t>(canvas: &mut Canvas, over: &[Point], under: &[Point], backdrop: &impl Fn(Point) -> &'t str) {
    for (point, direction) in meetings(over, under) {
        let along = |distance: f64| Point::new(point.x + direction.x * distance, point.y + direction.y * distance);
        canvas.gap(along(-4.0), along(4.0), backdrop(point), LINK_WIDTH + 2.0 * BRIDGE);
    }
}

fn shape(canvas: &mut Canvas, node: &Node, rect: Rect, paint: &Paint) {
    if is_frameless(node) {
        return;
    }
    let fill = paint.fill;
    let stroke = Some((paint.line, paint.width));
    let seam = Some((paint.seam, paint.width));
    let Rect { x, y, .. } = rect;
    let (right, bottom) = (rect.right(), rect.bottom());
    match node.role {
        Role::Store => {
            let (lid, low) = (y + LID, bottom - LID);
            let body = format!(
                "M{x} {lid}C{x} {} {right} {} {right} {lid}V{low}C{right} {} {x} {} {x} {low}Z",
                y - 6.0,
                y - 6.0,
                bottom + 6.0,
                bottom + 6.0
            );
            canvas.path(&body, fill, stroke);
            canvas.path(&format!("M{x} {lid}C{x} {} {right} {} {right} {lid}", y + 42.0, y + 42.0), "none", seam);
        }
        Role::Queue => {
            canvas.rect(rect, shapes::corner_radius(node.role, rect), fill, stroke);
            let left = format!("M{} {y}C{} {y} {} {bottom} {} {bottom}", x + 34.0, x + 4.0, x + 4.0, x + 34.0);
            let mirrored =
                format!("M{} {y}C{} {y} {} {bottom} {} {bottom}", right - 34.0, right - 4.0, right - 4.0, right - 34.0);
            canvas.path(&left, "none", seam);
            canvas.path(&mirrored, "none", seam);
        }
        Role::Decision => canvas.path(&diamond(rect), fill, stroke),
        Role::Icon | Role::Start | Role::End => {}
        _ => canvas.rect(rect, shapes::corner_radius(node.role, rect), fill, stroke),
    }
}

/// An event the flow ends on.
fn is_final(diagram: &Diagram, node: &Node) -> bool {
    let is_node = |end: Endpoint| matches!(end, Endpoint::Node(n) if diagram.nodes[n].name == node.name);
    node.role == Role::Event
        && diagram.edges().any(|edge| is_node(edge.to))
        && !diagram.edges().any(|edge| is_node(edge.from))
}

/// A diamond with rounded corners, drawn from one quadrant mirrored three times.
fn diamond(rect: Rect) -> String {
    let center = rect.center();
    let middle = Point::new(DIAMOND_BOX.width / 2.0, DIAMOND_BOX.height / 2.0);
    let (sx, sy) = (rect.width / DIAMOND_BOX.width, rect.height / DIAMOND_BOX.height);
    let at = |point: Point, mx: f64, my: f64| {
        let (x, y) = (center.x + mx * (point.x - middle.x) * sx, center.y + my * (point.y - middle.y) * sy);
        format!("{} {}", num(x), num(y))
    };
    let quadrant = |mx: f64, my: f64, clockwise: bool| {
        let [[start, a, b], [c, d, end]] = DIAMOND_CORNERS.map(|corner| corner.map(|point| at(point, mx, my)));
        if clockwise { format!("Q{a} {b}L{c}Q{d} {end}") } else { format!("Q{d} {c}L{b}Q{a} {start}") }
    };
    format!(
        "M{}{}{}{}{}Z",
        at(DIAMOND_CORNERS[0][0], 1.0, 1.0),
        quadrant(1.0, 1.0, true),
        quadrant(1.0, -1.0, false),
        quadrant(-1.0, -1.0, true),
        quadrant(-1.0, 1.0, false)
    )
}

/// Crosses out the name of what goes away, centred on `at`.
fn strike_name(canvas: &mut Canvas, node: &Node, content: &Content, at: Point, paint: &Paint) {
    if node.change != Some(Change::Removed) {
        return;
    }
    for (row, line) in content.name.iter().enumerate() {
        let at = Point::new(at.x, at.y + NAME.line_height * row as f64);
        delta::strike(canvas, line, at, NAME, paint.seam, Anchor::Middle);
    }
}

/// Writes the icon and the texts of an element. Returns where the icon is.
fn text(canvas: &mut Canvas, node: &Node, rect: Rect, content: &Content, paint: &Paint) -> Option<Rect> {
    let Paint { name: ink, description: secondary, symbol, .. } = *paint;
    let center = rect.center();
    if node.role == Role::Icon {
        if let Some(icon) = &node.icon {
            canvas.icon(icon, center, ICON, symbol);
        }
        let below = Point::new(center.x, center.y + ICON / 2.0 + 28.0);
        strike_name(canvas, node, content, below, paint);
        let next = canvas.lines(&content.name, below, NAME, ink, Anchor::Middle);
        canvas.lines(
            &content.description,
            Point::new(center.x, next - 2.0),
            content.description_style,
            secondary,
            Anchor::Middle,
        );
        return Some(Rect::centered(center, ICON, ICON));
    }
    let roomy = rect.height >= 160.0 && node.role != Role::Store;
    let size = if is_frameless(node) || roomy { 40.0 } else { 32.0 };
    // From the first baseline: up to the top of what is visible, then down to its bottom.
    let above = if node.icon.is_some() { ICON_LIFT + size * (1.0 - ICON_INSET) } else { CAP_HEIGHT };
    let names = NAME.line_height * (content.name.len() - 1) as f64;
    let texts = match content.description.len() {
        0 => 0.0,
        lines => DESCRIPTION_DROP + content.description_style.line_height * (lines - 1) as f64,
    };
    let first = if is_frameless(node) {
        // The links aim at the middle of the box, between the icon and the name.
        center.y + 16.0 - (names + (texts - DESCRIPTION_DROP).max(0.0)) / 2.0
    } else {
        // The front of a store starts under its lid.
        let middle = if node.role == Role::Store { center.y + LID } else { center.y };
        middle + (above - names - texts) / 2.0
    };
    let first = first.round();
    let icon = Rect::centered(Point::new(center.x, first - ICON_LIFT - size / 2.0), size, size);
    if let Some(name) = &node.icon {
        canvas.icon(name, icon.center(), size, symbol);
    }
    strike_name(canvas, node, content, Point::new(center.x, first), paint);
    let last = canvas.lines(&content.name, Point::new(center.x, first), NAME, ink, Anchor::Middle);
    let below = Point::new(center.x, last - NAME.line_height + DESCRIPTION_DROP);
    canvas.lines(&content.description, below, content.description_style, secondary, Anchor::Middle);
    node.icon.is_some().then_some(icon)
}
