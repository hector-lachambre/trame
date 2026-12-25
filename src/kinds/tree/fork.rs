//! What joins an element to those it holds: a stem, a line across, and an arm to each of them.

use crate::geometry::Point;
use crate::graph::Flow;
use crate::model::NodeId;

/// Straight run left between a turn and the next junction.
const RUN: f64 = 8.0;
/// An arm closer than this to the stem would look like a mistake, unless its neighbours are nearly as close.
const CLOSEST: f64 = 48.0;
const CLOSEST_SHARE: f64 = 0.25;

/// A part of the links that leave an element.
#[derive(Debug, Clone)]
pub struct Piece {
    pub from: NodeId,
    /// What it leads to.
    pub to: Vec<NodeId>,
    pub points: Vec<Point>,
    pub radius: f64,
    /// Kept straight at both ends.
    pub straight: f64,
}

impl Piece {
    pub fn line(from: NodeId, to: Vec<NodeId>, start: Point, end: Point) -> Self {
        Self { from, to, points: vec![start, end], radius: 0.0, straight: 0.0 }
    }
}

/// Where a fork leads: an axis, and how far the arm goes along it.
pub struct Arm {
    pub axis: f64,
    pub end: f64,
    pub to: Vec<NodeId>,
}

/// The stem starts at `start` on `axis`, and the line across is at `trunk`. The outer arms turn with a `radius`, the
/// others meet the line squarely.
pub fn fork(from: NodeId, flow: Flow, axis: f64, (start, trunk): (f64, f64), arms: &[Arm], radius: f64) -> Vec<Piece> {
    let point = |axis: f64, along: f64| match flow {
        Flow::Downward => Point::new(axis, along),
        Flow::Rightward => Point::new(along, axis),
    };
    let (first, last) = (&arms[0], &arms[arms.len() - 1]);
    let led = |arms: &mut dyn Iterator<Item = &Arm>| arms.flat_map(|arm| arm.to.clone()).collect::<Vec<_>>();
    if arms.len() == 1 {
        return vec![Piece::line(from, first.to.clone(), point(axis, start), point(axis, first.end))];
    }
    let inner = &arms[1..arms.len() - 1];
    let mut junctions: Vec<f64> = inner.iter().map(|arm| arm.axis).chain([axis]).collect();
    junctions.sort_by(f64::total_cmp);
    junctions.dedup();

    let mut pieces = vec![Piece::line(from, led(&mut arms.iter()), point(axis, start), point(axis, trunk))];
    pieces.extend(junctions.windows(2).map(|ends| {
        let is_beyond = |arm: &&Arm| if ends[1] <= axis { arm.axis <= ends[0] } else { arm.axis >= ends[1] };
        Piece::line(from, led(&mut arms.iter().filter(is_beyond)), point(ends[0], trunk), point(ends[1], trunk))
    }));
    pieces.extend(
        inner.iter().map(|arm| Piece::line(from, arm.to.clone(), point(arm.axis, trunk), point(arm.axis, arm.end))),
    );
    pieces.extend([(first, junctions[0]), (last, junctions[junctions.len() - 1])].map(|(arm, junction)| Piece {
        points: vec![point(junction, trunk), point(arm.axis, trunk), point(arm.axis, arm.end)],
        radius,
        straight: RUN,
        ..Piece::line(from, arm.to.clone(), point(axis, start), point(axis, trunk))
    }));
    pieces
}

/// Axes of things that stand side by side, around the middle of the outer ones. Each thing has its reach on both sides
/// of its axis, and `gap` is the space before it.
pub fn line_up(reaches: &[(f64, f64)], gap: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut axes = vec![0.0];
    for (at, pair) in reaches.windows(2).enumerate() {
        axes.push(axes[at] + pair[0].1 + gap(at + 1) + pair[1].0);
    }
    let last = axes.len() - 1;
    let away = |axes: &[f64], at: usize| axes[at] - axes[last] / 2.0;
    // An arm next to the stem goes on straight from it instead.
    let closest = (1..last).min_by(|&a, &b| away(&axes, a).abs().total_cmp(&away(&axes, b).abs()));
    let is_too_close = |&(at, shift): &(usize, f64)| {
        let spacing = (axes[at] - axes[at - 1]).min(axes[at + 1] - axes[at]);
        shift.abs() < CLOSEST.min(CLOSEST_SHARE * spacing)
    };
    if let Some((at, shift)) = closest.map(|at| (at, away(&axes, at))).filter(is_too_close) {
        let first_moved = if shift < 0.0 { at } else { at + 1 };
        axes[first_moved..].iter_mut().for_each(|axis| *axis += 2.0 * shift.abs());
    }
    let middle = axes[last] / 2.0;
    axes.into_iter().map(|axis| axis - middle).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_stand_around_the_middle_of_the_outer_ones() {
        assert_eq!(line_up(&[(10.0, 10.0)], |_| 40.0), [0.0]);
        assert_eq!(line_up(&[(10.0, 10.0), (30.0, 90.0)], |_| 40.0), [-40.0, 40.0]);
    }

    #[test]
    fn an_arm_next_to_the_stem_is_moved_onto_it() {
        for reaches in [[(10.0, 10.0), (20.0, 20.0), (30.0, 30.0)], [(30.0, 30.0), (20.0, 20.0), (10.0, 10.0)]] {
            // 70 on one side and 90 on the other become 90 on both.
            assert_eq!(line_up(&reaches, |_| 40.0), [-90.0, 0.0, 90.0]);
        }
        let far = line_up(&[(10.0, 10.0), (20.0, 20.0), (200.0, 0.0)], |_| 40.0);
        assert_eq!(far, [-165.0, -95.0, 165.0]);
    }
}
