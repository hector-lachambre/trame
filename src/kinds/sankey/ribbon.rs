//! The shape of a flow: a band that is as high from one end to the other, level at both of them.

use std::fmt::Write;

use crate::geometry::{Point, Rect};
use crate::svg::num;

/// Between two places where a ribbon is compared with something else.
pub const STRIDE: f64 = 8.0;
/// How much of a curve the seam between two ribbons follows.
const SEAM: f64 = 0.125;

/// A level part of a ribbon, along its top edge.
#[derive(Debug, Clone, Copy)]
pub struct Run {
    pub from: f64,
    pub to: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct Ribbon {
    /// A curve joins each one to the next.
    runs: Vec<Run>,
    pub height: f64,
}

impl Ribbon {
    pub fn new(runs: impl IntoIterator<Item = Run>, height: f64) -> Self {
        let mut merged: Vec<Run> = Vec::new();
        for run in runs {
            match merged.last_mut() {
                Some(last) if (last.y - run.y).abs() < 0.005 => last.to = run.to,
                _ => merged.push(run),
            }
        }
        Self { runs: merged, height }
    }

    pub fn start(&self) -> f64 {
        self.runs[0].from
    }

    pub fn end(&self) -> f64 {
        self.runs[self.runs.len() - 1].to
    }

    /// The ordinate of its top edge.
    pub fn top(&self, x: f64) -> f64 {
        let next = self.runs.iter().position(|run| x <= run.to).unwrap_or(self.runs.len() - 1);
        let run = self.runs[next];
        if next == 0 || x >= run.from {
            return run.y;
        }
        let last = self.runs[next - 1];
        last.y + (run.y - last.y) * rise((x - last.to) / (run.from - last.to))
    }

    pub fn bottom(&self, x: f64) -> f64 {
        self.top(x) + self.height
    }

    /// Whether it goes as high and as low as this, somewhere.
    fn reaches(&self, top: f64, bottom: f64) -> bool {
        self.runs.iter().any(|run| run.y < bottom) && self.runs.iter().any(|run| run.y + self.height > top)
    }

    pub fn touches(&self, area: Rect) -> bool {
        let from = area.x.max(self.start());
        let to = area.right().min(self.end());
        let steps = ((to - from) / STRIDE).ceil();
        from <= to
            && self.reaches(area.y, area.bottom())
            && (0..=steps as usize).any(|step| {
                let x = (from + STRIDE * step as f64).min(to);
                self.top(x) < area.bottom() && self.bottom(x) > area.y
            })
    }

    /// Whether an area is inside, away from both edges. They only go up or down along a text.
    pub fn holds(&self, area: Rect) -> bool {
        [area.x, area.right()].iter().all(|&x| self.top(x) <= area.y && self.bottom(x) >= area.bottom())
    }

    /// The surface that two ribbons share.
    pub fn overlap(&self, other: &Ribbon) -> f64 {
        let from = self.start().max(other.start());
        let to = self.end().min(other.end());
        let is_near = other.runs.iter().any(|run| self.reaches(run.y, run.y + other.height));
        let steps = if is_near { ((to - from) / STRIDE).max(0.0) as usize } else { 0 };
        let shared = |step: usize| {
            let x = from + STRIDE * step as f64;
            (self.bottom(x).min(other.bottom(x)) - self.top(x).max(other.top(x))).max(0.0)
        };
        STRIDE * (0..steps).map(shared).sum::<f64>()
    }

    /// The closed outline: the top edge, then the bottom one on the way back.
    pub fn outline(&self) -> String {
        let first = self.runs[0];
        let mut data = format!("M{} {}", num(first.from), num(first.y));
        follow(&mut data, self.runs.iter().map(|run| (run.from, run.to, run.y)));
        let bottom = |run: &Run| run.y + self.height;
        let _ = write!(data, "V{}", num(bottom(&self.runs[self.runs.len() - 1])));
        follow(&mut data, self.runs.iter().rev().map(|run| (run.to, run.from, bottom(run))));
        data.push('Z');
        data
    }

    /// The line in its middle.
    pub fn spine(&self) -> String {
        let middle = |run: &Run| run.y + self.height / 2.0;
        let first = self.runs[0];
        let mut data = format!("M{} {}", num(first.from), num(middle(&first)));
        follow(&mut data, self.runs.iter().map(|run| (run.from, run.to, middle(run))));
        data
    }
}

/// Goes along level runs, each with its start, its end and its ordinate, and along the curves that join them. The handles
/// of a curve are level, in the middle of its way.
fn follow(data: &mut String, runs: impl Iterator<Item = (f64, f64, f64)>) {
    let mut last: Option<(f64, f64)> = None;
    for (from, to, y) in runs {
        if let Some((x, before)) = last {
            let (middle, before, x, y) = (num(f64::midpoint(x, from)), num(before), num(from), num(y));
            let _ = write!(data, "C{middle} {before} {middle} {y} {x} {y}");
        }
        if from != to {
            let _ = write!(data, "H{}", num(to));
        }
        last = Some((to, y));
    }
}

/// How far up such a curve is, from 0 to 1, at a share of its width.
fn rise(width: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let t = f64::midpoint(low, high);
        if 1.5 * t * (1.0 - t) + t * t * t < width { low = t } else { high = t }
    }
    low * low * (3.0 - 2.0 * low)
}

/// The line between two ribbons that leave a face one under the other: level up to `turn`, then between their curves, that
/// both stop at `far`. Returns its path, and where it ends.
pub fn seam(upper: &Ribbon, lower: &Ribbon, face: f64, turn: f64, far: f64) -> (String, Point) {
    let start = Point::new(turn, lower.top(face));
    let end = Point::new(far, f64::midpoint(upper.bottom(far), lower.top(far)));
    let middle = f64::midpoint(turn, far);
    let handles = [start, Point::new(middle, start.y), Point::new(middle, end.y), end];
    // The first part of the curve, after de Casteljau.
    let first = [0, 1, 2].map(|i| handles[i].lerp(handles[i + 1], SEAM));
    let second = [0, 1].map(|i| first[i].lerp(first[i + 1], SEAM));
    let tip = second[0].lerp(second[1], SEAM);
    let mut data = level_seam(lower, face, turn);
    let _ = write!(data, "C");
    for point in [first[0], second[0], tip] {
        let _ = write!(data, "{} {} ", num(point.x), num(point.y));
    }
    (data.trim_end().to_owned(), tip)
}

pub fn level_seam(lower: &Ribbon, face: f64, turn: f64) -> String {
    format!("M{} {}H{}", num(face), num(lower.top(face)), num(turn))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ribbon() -> Ribbon {
        Ribbon::new([Run { from: 0.0, to: 10.0, y: 0.0 }, Run { from: 110.0, to: 120.0, y: 50.0 }], 8.0)
    }

    #[test]
    fn a_ribbon_is_as_high_everywhere() {
        let ribbon = ribbon();
        assert_eq!((ribbon.top(5.0), ribbon.top(115.0)), (0.0, 50.0));
        assert!((ribbon.top(60.0) - 25.0).abs() < 0.01, "half way in the middle");
        assert_eq!(ribbon.outline(), "M0 0H10C60 0 60 50 110 50H120V58H110C60 58 60 8 10 8H0Z");
        assert_eq!(ribbon.spine(), "M0 4H10C60 4 60 54 110 54H120");
    }

    #[test]
    fn a_ribbon_touches_what_it_goes_over() {
        let ribbon = ribbon();
        assert!(ribbon.touches(Rect::new(50.0, 20.0, 20.0, 10.0)));
        assert!(!ribbon.touches(Rect::new(50.0, 60.0, 20.0, 10.0)));
        assert!(!ribbon.touches(Rect::new(130.0, 50.0, 20.0, 10.0)));
    }

    #[test]
    fn level_runs_are_a_single_one() {
        let runs = [Run { from: 0.0, to: 0.0, y: 4.0 }, Run { from: 90.0, to: 100.0, y: 4.0 }];
        assert_eq!(Ribbon::new(runs, 2.0).outline(), "M0 4H100V6H0Z");
    }
}
