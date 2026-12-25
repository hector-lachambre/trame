//! The curves: a ribbon that gets thinner under each main idea, then a line of one width for each of the others.

use super::idea::{EMPHASIS, Run};
use crate::geometry::Point;
use crate::svg::{Canvas, num};

/// Half of the width of a main branch: where it leaves the subject, where its name starts, and where it forks.
const ROOT: f64 = 6.0;
const NAME: f64 = 3.0;
const FORK: f64 = 2.0;
/// Where the handles of a main branch are, as shares of its way from each end, then those of the others.
const MAIN_HANDLES: (f64, f64) = (0.32, 0.52);
const HANDLES: (f64, f64) = (0.45, 0.5);
/// From so many branches on, they part earlier, or the start of their fork would be a dark mass.
pub const CROWD: usize = 12;
const CROWD_LEAVING: f64 = 0.15;

/// Where a branch leaves another one or the subject, with its siblings.
#[derive(Debug, Clone, Copy)]
pub struct Fork {
    pub start: Point,
    pub branches: usize,
}

/// The middle of a branch, up to its run.
pub struct Curve([Point; 4]);

impl Curve {
    pub fn main(fork: Fork, end: Point) -> Self {
        Self::new(fork, end, MAIN_HANDLES)
    }

    fn new(Fork { start, branches }: Fork, end: Point, (leaving, arriving): (f64, f64)) -> Self {
        let leaving = if branches < CROWD { leaving } else { CROWD_LEAVING };
        let length = end.x - start.x;
        Self([
            start,
            Point::new(start.x + leaving * length, start.y),
            Point::new(end.x - arriving * length, end.y),
            end,
        ])
    }

    /// The height it has reached at `x`, for a curve that goes to the right.
    pub fn y_at(&self, x: f64) -> f64 {
        let at = |t: f64| {
            let [a, b, c, d] = self.0;
            let (first, second, third) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            first.lerp(second, t).lerp(second.lerp(third, t), t)
        };
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..24 {
            let middle = f64::midpoint(low, high);
            if at(middle).x < x { low = middle } else { high = middle }
        }
        at(low).y
    }
}

pub fn draw_main(canvas: &mut Canvas, fork: Fork, run: Run, is_highlighted: bool) {
    let theme = canvas.theme;
    let Curve([start, leaving, arriving, _]) = Curve::main(fork, Point::new(run.from, run.y));
    // On a slope, both edges move along the branch so that it keeps its width.
    let slope = 2.0 * (run.y - start.y) / (run.from - start.x);
    let shift = ROOT * slope / (slope.hypot(1.0) + 1.0);
    let edge = |side: f64| [leaving.x - side * shift, arriving.x - side * shift].map(|x| num(x.round()));
    let ([out, bend], [back, turn]) = (edge(-1.0), edge(1.0));
    let sweep = u8::from(run.to > run.from);
    let at = |y: f64, side: f64| num(y + side);
    let [x, from, to] = [start.x, run.from, run.to].map(num);
    let ribbon = format!(
        "M{x} {}C{out} {} {bend} {} {from} {}L{to} {}A{FORK} {FORK} 0 0 {sweep} {to} {}L{from} {}C{turn} {} {back} {} {x} {}Z",
        at(start.y, -ROOT),
        at(start.y, -ROOT),
        at(run.y, -NAME),
        at(run.y, -NAME),
        at(run.y, -FORK),
        at(run.y, FORK),
        at(run.y, NAME),
        at(run.y, NAME),
        at(start.y, ROOT),
        at(start.y, ROOT),
    );
    canvas.path(&ribbon, &theme.link, None);
    if is_highlighted {
        let (name, fork) = (NAME + EMPHASIS / 2.0, FORK + EMPHASIS / 2.0);
        let marked = format!(
            "M{from} {}L{to} {}A{fork} {fork} 0 0 {sweep} {to} {}L{from} {}Z",
            at(run.y, -name),
            at(run.y, -fork),
            at(run.y, fork),
            at(run.y, name),
        );
        canvas.path(&marked, &theme.accent, None);
    }
}

/// The branch of an idea that another one holds.
pub fn draw(canvas: &mut Canvas, fork: Fork, run: Run, width: f64, is_highlighted: bool) {
    let theme = canvas.theme;
    let Curve([start, leaving, arriving, _]) = Curve::new(fork, Point::new(run.from, run.y), HANDLES);
    let [x, y, from, to, level] = [start.x, start.y, run.from, run.to, run.y].map(num);
    let bend = format!("C{} {y} {} {level} {from} {level}", num(leaving.x.round()), num(arriving.x.round()));
    let bend = if y == level { "" } else { &bend };
    let mut line = |data: String, color: &str, width: f64| canvas.path(&data, "none", Some((color, width)));
    if is_highlighted {
        line(format!("M{x} {y}{bend}H{from}"), &theme.link, width);
        line(format!("M{from} {level}H{to}"), &theme.accent, width + EMPHASIS);
    } else {
        line(format!("M{x} {y}{bend}H{to}"), &theme.link, width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_from_one_end_to_the_other() {
        let curve = Curve::main(Fork { start: Point::new(0.0, 0.0), branches: 1 }, Point::new(100.0, 50.0));
        assert!(curve.y_at(0.0).abs() < 0.01 && (curve.y_at(100.0) - 50.0).abs() < 0.01);
        let heights: Vec<f64> = (0..=10).map(|step| curve.y_at(10.0 * f64::from(step))).collect();
        assert!(heights.windows(2).all(|pair| pair[0] < pair[1]), "{heights:?}");
    }
}
