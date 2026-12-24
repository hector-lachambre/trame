//! Swimlanes: a process that goes through several people, teams or systems, one lane for each.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::geometry::{Point, Rect, Size};
use crate::grammar::*;
use crate::graph::{Flow, lane_flow};
use crate::model::{Diagram, Edge, Endpoint, Group};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, num};
use crate::text::{Fonts, GROUP_TITLE};

pub const GRAMMAR: Grammar = Grammar {
    // Its links always have right angles.
    options: &[SUBTITLE, THEME, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[STEP, DECISION, EVENT, STORE, LANE, GRID]],
    hints: &[("group", "a swimlane has none: a `lane` gathers the steps of one person, team or system")],
    check_place,
    check_link,
    check_grid,
    ..Grammar::GRAPH
};

const LANE: Keyword = Keyword { word: "lane", options: &[ICON], ..GROUP };

/// The titles wrap early: the room they take is lost for the process.
const TITLE_LIMIT: f64 = 152.0;
const ICON_SIZE: f64 = 32.0;
const ICON_GAP: f64 = 6.0;
/// Space around the titles, in the header of their lane.
const PADDING: Size = Size { width: 24.0, height: 16.0 };
const RADIUS: f64 = 24.0;
const FRAME_WIDTH: f64 = 1.5;

/// Refuses what cannot stand where it is written: a lane in a lane, an element outside of them.
fn check_place(what: &str, name: &str, open: Option<&Group>, span: Span) -> Result<()> {
    let error = match (what, open) {
        ("lane", Some(open)) => Diagnostic::at(span, format!("this lane is inside the lane `{}`", open.name))
            .help("lanes follow each other: close the first one with a `}` before this line"),
        ("lane", None) | (_, Some(_)) => return Ok(()),
        (role, None) => Diagnostic::at(span, format!("`{name}` is outside the lanes"))
            .help(format!("write it in the lane of the one who does it: `lane employee {{`, `{role} {name}`, `}}`")),
    };
    Err(error)
}

/// Refuses the links that a process cannot have.
fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    for end in [edge.from, edge.to] {
        if let Endpoint::Group(lane) = end {
            let name = &diagram.groups[lane].name;
            return Err(Diagnostic::at(edge.span, format!("`{name}` is a lane, and a process goes through steps"))
                .help("link one of its elements instead"));
        }
    }
    if edge.both_ways {
        return Err(
            Diagnostic::at(edge.span, "a process goes one way").help("write `->`, and another link for the way back")
        );
    }
    Ok(())
}

/// Refuses a `grid` that mixes the lanes or changes their order.
fn check_grid(diagram: &Diagram, span: Span) -> Result<()> {
    let cells = diagram.grid.as_deref().unwrap_or_default();
    match lane_flow(diagram, cells) {
        Some(_) => Ok(()),
        None => Err(Diagnostic::at(span, "the lanes are mixed in the grid")
            .help("give each lane rows of its own, or columns of its own, in the order of the source")),
    }
}

fn title_lines(lane: &Group, fonts: &Fonts) -> Vec<String> {
    fonts.wrap(&lane.title, GROUP_TITLE, TITLE_LIMIT)
}

/// Size of the title of a lane, with its icon.
pub fn measure_title(lane: &Group, fonts: &Fonts) -> Size {
    let lines = title_lines(lane, fonts);
    let icon = if lane.icon.is_some() { ICON_SIZE + ICON_GAP } else { 0.0 };
    Size {
        width: fonts.widest(&lines, GROUP_TITLE).ceil(),
        height: GROUP_TITLE.line_height * lines.len() as f64 + icon,
    }
}

/// The room that all the titles need: a width at the left of the lanes, or a height above them.
pub fn measure_header(titles: &[Size]) -> Size {
    let largest = |extent: fn(&Size) -> f64| titles.iter().map(extent).fold(0.0, f64::max);
    Size {
        width: ceil8(largest(|title| title.width) + 2.0 * PADDING.width),
        height: ceil8(largest(|title| title.height) + 2.0 * PADDING.height),
    }
}

/// Where the title of a lane is written.
pub fn header(lane: Rect, size: Size, flow: Flow) -> Rect {
    match flow {
        Flow::Rightward => Rect { width: size.width, ..lane },
        Flow::Downward => Rect { height: size.height, ..lane },
    }
}

/// Paints the lanes: a single frame, their titles on a darker band, and a line between two of them.
pub fn draw_lanes(canvas: &mut Canvas, lanes: &[Rect], size: Size, flow: Flow) {
    let theme = canvas.theme;
    let (first, last) = (lanes[0], lanes[lanes.len() - 1]);
    let pool = Rect::new(first.x, first.y, last.right() - first.x, last.bottom() - first.y);
    canvas.rect(pool, RADIUS, theme.group(0), None);
    let Rect { x, y, .. } = pool;
    let titles = header(pool, size, flow);
    let (right, bottom, r) = (num(titles.right()), num(titles.bottom()), RADIUS);
    let (left, top) = (num(x), num(y));
    let (after_x, after_y) = (num(x + r), num(y + r));
    let band = match flow {
        Flow::Rightward => {
            let low = num(titles.bottom() - r);
            format!(
                "M{right} {top}V{bottom}H{after_x}A{r} {r} 0 0 1 {left} {low}V{after_y}A{r} {r} 0 0 1 {after_x} {top}Z"
            )
        }
        Flow::Downward => {
            let far = num(titles.right() - r);
            format!(
                "M{left} {bottom}V{after_y}A{r} {r} 0 0 1 {after_x} {top}H{far}A{r} {r} 0 0 1 {right} {after_y}V{bottom}Z"
            )
        }
    };
    canvas.path(&band, theme.group(2), None);
    let stroke = Some((theme.frame.as_str(), FRAME_WIDTH));
    for lane in &lanes[1..] {
        let line = match flow {
            Flow::Rightward => format!("M{left} {}H{}", num(lane.y), num(pool.right())),
            Flow::Downward => format!("M{} {top}V{}", num(lane.x), num(pool.bottom())),
        };
        canvas.path(&line, "none", stroke);
    }
    let edge = match flow {
        Flow::Rightward => format!("M{right} {top}V{bottom}"),
        Flow::Downward => format!("M{left} {bottom}H{right}"),
    };
    canvas.path(&edge, "none", stroke);
    canvas.rect(pool, RADIUS, "none", stroke);
}

/// Writes the title of a lane in `area`, under its icon.
pub fn draw_title(canvas: &mut Canvas, lane: &Group, area: Rect) {
    let theme = canvas.theme;
    let center = area.center().x;
    let mut top = area.y;
    if let Some(icon) = &lane.icon {
        canvas.icon(icon, Point::new(center, top + ICON_SIZE / 2.0), ICON_SIZE, &theme.symbol);
        top += ICON_SIZE + ICON_GAP;
    }
    let lines = title_lines(lane, canvas.fonts);
    canvas.lines(&lines, Point::new(center, top + 21.0), GROUP_TITLE, &theme.symbol, Anchor::Middle);
}
