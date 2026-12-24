//! The frame around the lanes, with their titles on a darker band.

use crate::delta;
use crate::geometry::{Point, Rect, Size};
use crate::graph::Flow;
use crate::model::{Change, Group};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, num};
use crate::text::{Fonts, GROUP_TITLE};

/// The titles wrap early: the room they take is lost for the process.
const TITLE_LIMIT: f64 = 152.0;
const ICON_SIZE: f64 = 32.0;
const ICON_GAP: f64 = 6.0;
/// Space around the titles, in the header of their lane.
const PADDING: Size = Size { width: 24.0, height: 16.0 };
const RADIUS: f64 = 24.0;
const FRAME_WIDTH: f64 = 1.5;

fn title_lines(lane: &Group, fonts: &Fonts) -> Vec<String> {
    fonts.wrap(&lane.title, GROUP_TITLE, TITLE_LIMIT)
}

/// Size of the title of a lane, with its icon.
pub fn measure_title(lane: &Group, fonts: &Fonts) -> Size {
    let lines = title_lines(lane, fonts);
    // The sign of a change stands beside the icon, or in its place.
    let icon = if lane.icon.is_some() || lane.change.is_some() { ICON_SIZE + ICON_GAP } else { 0.0 };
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

/// The title of a lane faces its elements, whatever the links need on one side of them.
pub fn place_title(header: Rect, content: Rect, title: Size, flow: Flow) -> Rect {
    let (middle, content) = (header.center(), content.center());
    // As close to the elements as the header has room for.
    let facing = |middle: f64, content: f64, room: f64| {
        let shift = (room / 2.0).max(0.0);
        content.clamp(middle - shift, middle + shift)
    };
    let center = match flow {
        Flow::Rightward => Point::new(middle.x, facing(middle.y, content.y, header.height - title.height)),
        Flow::Downward => Point::new(facing(middle.x, content.x, header.width - title.width), middle.y),
    };
    Rect::centered(center, title.width, title.height)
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

/// Writes the titles of the lanes. When these stand side by side, their icons are on one line.
pub fn draw_titles(canvas: &mut Canvas, lanes: &[Group], areas: &[Rect], flow: Flow) {
    let highest = areas.iter().map(|area| area.y).fold(f64::INFINITY, f64::min);
    for (lane, area) in lanes.iter().zip(areas) {
        let has_symbol = lane.icon.is_some() || lane.change.is_some();
        let y = if has_symbol && flow == Flow::Downward { highest } else { area.y };
        draw_title(canvas, lane, Rect { y, ..*area });
    }
}

/// Writes the title of a lane in `area`, under its icon.
fn draw_title(canvas: &mut Canvas, lane: &Group, area: Rect) {
    let theme = canvas.theme;
    let center = area.center().x;
    let mut top = area.y;
    let middle = Point::new(center, top + ICON_SIZE / 2.0);
    if let Some(icon) = &lane.icon {
        canvas.icon(icon, middle, ICON_SIZE, &theme.symbol);
    }
    if let Some(change) = lane.change {
        let aside = if lane.icon.is_some() { ICON_SIZE / 2.0 + delta::TITLE_SIGN + 5.0 } else { 0.0 };
        delta::draw_sign(canvas, change, Point::new(center + aside, middle.y), delta::TITLE_SIGN);
    }
    if lane.icon.is_some() || lane.change.is_some() {
        top += ICON_SIZE + ICON_GAP;
    }
    let lines = title_lines(lane, canvas.fonts);
    let ink = if lane.change.is_some() { &theme.ink } else { &theme.symbol };
    if lane.change == Some(Change::Removed) {
        for (row, line) in lines.iter().enumerate() {
            let at = Point::new(center, top + 21.0 + row as f64 * GROUP_TITLE.line_height);
            delta::strike(canvas, line, at, GROUP_TITLE, &theme.removed, Anchor::Middle);
        }
    }
    canvas.lines(&lines, Point::new(center, top + 21.0), GROUP_TITLE, ink, Anchor::Middle);
}
