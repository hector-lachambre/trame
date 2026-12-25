//! The text of a task, which stands beside its bar: its name, its dates, and what it waits for.

use crate::geometry::{Point, Rect};
use crate::svg::{Anchor, Canvas};
use crate::text::Fonts;
use crate::time::label::{DETAIL, Label, NAME, STRONG, Tone};

/// Between the name and the dates, and between the word that introduces the tasks before and their names.
const DATES_GAP: f64 = 12.0;
const BEFORE_GAP: f64 = 6.0;

/// Widest text, and the narrowest place where it is worth trying.
const WIDEST: f64 = 640.0;
const NARROWEST: f64 = 160.0;
/// Between a bar and its text: on its side, over it and under it.
const BESIDE: f64 = 14.0;
const OVER: f64 = 5.0;
const UNDER: f64 = 5.0;

/// What a label says.
#[derive(Default)]
pub struct Content<'a> {
    pub name: &'a str,
    pub dates: String,
    pub is_highlighted: bool,
    /// Why it is highlighted.
    pub meaning: Option<&'a str>,
    pub description: Option<&'a str>,
    /// The word that introduces the tasks it waits for, and their names.
    pub before: Option<(&'a str, String)>,
}

impl Content<'_> {
    /// Its text, on lines that are no wider than `limit`.
    pub fn label(&self, limit: f64, fonts: &Fonts) -> Label {
        let mut label = self.heading(limit, fonts);
        label.stack(self.details(limit, fonts), 0.0);
        label
    }

    /// The name and the dates.
    fn heading(&self, limit: f64, fonts: &Fonts) -> Label {
        let mut label = Label::default();
        label.write(self.name, NAME, if self.is_highlighted { Tone::Accent } else { Tone::Ink }, limit, fonts);
        if label.last_width() + DATES_GAP + fonts.width(&self.dates, DETAIL) <= limit {
            label.append(&self.dates, DETAIL, Tone::Secondary, DATES_GAP, fonts);
        } else {
            label.write(&self.dates, DETAIL, Tone::Secondary, limit, fonts);
        }
        label
    }

    /// Everything else, which can be nothing.
    fn details(&self, limit: f64, fonts: &Fonts) -> Label {
        let mut label = Label::default();
        self.meaning.into_iter().for_each(|text| label.write(text, STRONG, Tone::Accent, limit, fonts));
        self.description.into_iter().for_each(|text| label.write(text, DETAIL, Tone::Secondary, limit, fonts));
        if let Some((word, names)) = &self.before {
            let indent = fonts.width(word, STRONG) + BEFORE_GAP;
            for (rank, names) in fonts.wrap(names, DETAIL, limit - indent).iter().enumerate() {
                label.break_line(DETAIL);
                if rank == 0 {
                    label.append(word, STRONG, Tone::Secondary, 0.0, fonts);
                }
                label.append(names, DETAIL, Tone::Secondary, indent - label.last_width(), fonts);
            }
        }
        label
    }
}

/// The side of a bar where a label stands, against it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Right,
    Left,
    /// The name and the dates over the bar, and the rest under it.
    Around,
}

/// A label with its place around a bar.
pub struct Placed {
    /// What is beside the bar or over it, then what is under it.
    label: Label,
    under: Label,
    side: Side,
    /// Its left side.
    x: f64,
}

impl Placed {
    /// On the right of the bar, unless it takes less height on its left or around it.
    pub fn new(content: &Content, bar: Rect, (left, right): (f64, f64), fonts: &Fonts) -> Self {
        let place = |side: Side| {
            let room = match side {
                Side::Right => right - bar.right() - BESIDE,
                Side::Left => bar.x - BESIDE - left,
                Side::Around => right - left,
            };
            let limit = room.clamp(NARROWEST, WIDEST);
            let (label, under) = match side {
                Side::Around => (content.heading(limit, fonts), content.details(limit, fonts)),
                _ => (content.label(limit, fonts), Label::default()),
            };
            let width = label.size.width.max(under.size.width);
            let x = match side {
                Side::Right => bar.right() + BESIDE,
                Side::Left => bar.x - BESIDE - width,
                Side::Around => bar.x.min(right - width),
            };
            (width <= room).then_some(Self { label, under, side, x })
        };
        let candidates = [Side::Right, Side::Left, Side::Around].into_iter().filter_map(place);
        let lowest = candidates.min_by(|a, b| a.height(bar).total_cmp(&b.height(bar)));
        lowest.expect("the drawing is wider than a label")
    }

    /// What the label and the bar take together.
    pub fn height(&self, bar: Rect) -> f64 {
        let (label, under) = (self.label.size.height, self.under.size.height);
        match self.side {
            Side::Around => label + OVER + bar.height + if under > 0.0 { UNDER + under } else { 0.0 },
            _ => label.max(bar.height),
        }
    }

    /// The middle of the bar, in a row of this middle.
    pub fn bar_middle(&self, bar: Rect, middle: f64) -> f64 {
        match self.side {
            Side::Around => middle - self.height(bar) / 2.0 + self.label.size.height + OVER + bar.height / 2.0,
            _ => middle,
        }
    }

    /// Writes the label around its bar, in a row of this middle.
    pub fn draw(&self, canvas: &mut Canvas, bar: Rect, middle: f64) {
        let height = if self.side == Side::Around { self.height(bar) } else { self.label.size.height };
        let anchor = if self.side == Side::Left { Anchor::End } else { Anchor::Start };
        self.label.draw(canvas, Point::new(self.x, middle - height / 2.0), anchor);
        self.under.draw(canvas, Point::new(self.x, bar.bottom() + UNDER), anchor);
    }
}
