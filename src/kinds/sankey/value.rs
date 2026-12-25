//! Where the quantity of each flow is written: on its ribbon, as close to its start as possible.

use super::network::FlowId;
use super::ribbon::{Ribbon, STRIDE};
use crate::geometry::{Point, Rect};
use crate::text::{Fonts, LABEL};

/// From the bars to a value.
const START: f64 = 12.0;
/// Clear space on the sides of a value, then over and under it: in the ribbon that holds it, or around it when it
/// interrupts a thinner one.
const INSIDE: (f64, f64) = (0.0, 2.5);
const AROUND: (f64, f64) = (6.0, 2.0);

pub struct Value {
    /// What it takes of the drawing.
    pub area: Rect,
    pub baseline: Point,
    /// Whether it interrupts its ribbon, too thin to hold it.
    pub is_over: bool,
}

/// How long a ribbon stays level to hold its value, when it is thick enough for it.
pub fn level(text: &str, thickness: f64, fonts: &Fonts) -> Option<f64> {
    let height = fonts.ascent(text, LABEL) + fonts.descent(text, LABEL) + 2.0 * INSIDE.1;
    (thickness >= height).then(|| START + fonts.width(text, LABEL))
}

/// The first place where a text touches nothing but its ribbon: inside, or over it when it is too thin.
pub fn place(text: &str, flow: FlowId, ribbons: &[Ribbon], taken: &[Rect], fonts: &Fonts) -> Option<Value> {
    let ribbon = &ribbons[flow];
    let (width, ascent) = (fonts.width(text, LABEL), fonts.ascent(text, LABEL));
    let height = ascent + fonts.descent(text, LABEL);
    let first = ribbon.start() + START + width / 2.0;
    let last = ribbon.end() - START - width / 2.0;
    let places = |margin: (f64, f64)| {
        let middles = (0..).map(move |step| first + STRIDE * f64::from(step)).take_while(move |&middle| middle <= last);
        middles.map(move |x| {
            let center = Point::new(x, ribbon.top(x) + ribbon.height / 2.0);
            Rect::centered(center, width + 2.0 * margin.0, height + 2.0 * margin.1)
        })
    };
    let is_free = |area: &Rect| {
        let mut others = ribbons.iter().enumerate().filter(|(other, _)| *other != flow);
        !taken.iter().any(|other| other.overlaps(*area)) && !others.any(|(_, ribbon)| ribbon.touches(*area))
    };
    let inside = places(INSIDE).find(|area| ribbon.holds(*area) && is_free(area));
    let (area, margin) = inside.map(|area| (area, INSIDE)).or_else(|| Some((places(AROUND).find(is_free)?, AROUND)))?;
    let baseline = Point::new(area.x + margin.0, area.y + margin.1 + ascent);
    Some(Value { area, baseline, is_over: inside.is_none() })
}
