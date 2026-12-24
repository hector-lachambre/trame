//! Organic links: right angles relaxed into elastic ropes.
//!
//! Each link starts from its orthogonal route, which is known to be free of obstacles, and behaves
//! like a rope in a physics engine: tension shortens it, stiffness smooths its curvature, nodes and
//! neighbouring ropes push it away. Its ends stay perpendicular to the elements. The integration is
//! implicit (an active contour), so it is stable, converges in a few hundred steps, and always gives
//! the same curve for the same input.

use crate::geometry::{Point, Rect, resample};

use super::layout::count_crossings;

const STEP: f64 = 8.0;
const ITERATIONS: usize = 320;
const TENSION: f64 = 0.03;
const STIFFNESS: f64 = 1.0;
const INERTIA: f64 = 0.06;
const NODE_CLEARANCE: f64 = 18.0;
const ROPE_CLEARANCE: f64 = 18.0;
/// Straight run kept at both ends.
const START_RUN: f64 = 8.0;
const END_RUN: f64 = 18.0;

struct Rope {
    points: Vec<Point>,
    /// Fixed points at each end.
    held: (usize, usize),
}

/// Relaxes the links together. A link that cannot relax without touching something keeps its route,
/// drawn with rounded corners.
pub fn relax(links: &[Vec<Point>], obstacles: &[Rect]) -> Vec<Option<Vec<Point>>> {
    let mut ropes: Vec<Option<Rope>> = links.iter().map(|link| (link.len() > 2).then(|| Rope::new(link))).collect();
    let still: Vec<Vec<Point>> = links.iter().map(|link| resample(link, STEP)).collect();
    let crossing_pairs = crossing_pairs(links);
    // A link may start inside the box of its own element, when the outline is not a rectangle.
    let obstacles: Vec<Vec<Rect>> = links
        .iter()
        .map(|link| {
            let ends = [link[0], link[link.len() - 1]];
            obstacles.iter().copied().filter(|o| !ends.iter().any(|end| o.inflate(-2.0).contains(*end))).collect()
        })
        .collect();
    for _ in 0..ITERATIONS {
        let snapshot: Vec<Vec<Stretch>> = ropes
            .iter()
            .zip(&still)
            .map(|(rope, still)| stretches(rope.as_ref().map_or(still, |r| &r.points)))
            .collect();
        for (link, rope) in ropes.iter_mut().enumerate() {
            let Some(rope) = rope else { continue };
            let neighbours = snapshot
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != link && !crossing_pairs.contains(&(link.min(*other), link.max(*other))));
            let reach = bounds(&rope.points).inflate(ROPE_CLEARANCE);
            let neighbours: Vec<&Stretch> =
                neighbours.flat_map(|(_, s)| s).filter(|s| s.bounds.overlaps(reach)).collect();
            rope.advance(&obstacles[link], &neighbours);
        }
    }
    let mut curves: Vec<Option<Vec<Point>>> = ropes.into_iter().map(|rope| rope.map(|rope| rope.points)).collect();
    for (link, curve) in curves.iter_mut().enumerate() {
        let touches = |points: &Vec<Point>| {
            obstacles[link].iter().any(|o| o.inflate(5.0).hit_by_line(&points[2..points.len() - 3]))
        };
        if curve.as_ref().is_some_and(|points| points.len() < 7 || touches(points)) {
            *curve = None;
        }
    }
    let drawn: Vec<Vec<Point>> = curves.iter().zip(links).map(|(c, link)| c.as_ref().unwrap_or(link).clone()).collect();
    if count_crossings(&drawn) > count_crossings(links) {
        return vec![None; links.len()];
    }
    curves
}

/// A few consecutive points of a rope, and the area where they push other ropes.
struct Stretch {
    points: Vec<Point>,
    bounds: Rect,
}

fn stretches(points: &[Point]) -> Vec<Stretch> {
    let stretch =
        |points: &[Point]| Stretch { points: points.to_vec(), bounds: bounds(points).inflate(ROPE_CLEARANCE) };
    points.chunks(12).map(stretch).collect()
}

fn bounds(points: &[Point]) -> Rect {
    let (mut low, mut high) = (points[0], points[0]);
    for point in points {
        (low.x, low.y) = (low.x.min(point.x), low.y.min(point.y));
        (high.x, high.y) = (high.x.max(point.x), high.y.max(point.y));
    }
    Rect::new(low.x, low.y, high.x - low.x, high.y - low.y)
}

fn crossing_pairs(links: &[Vec<Point>]) -> std::collections::HashSet<(usize, usize)> {
    let mut pairs = std::collections::HashSet::new();
    for i in 0..links.len() {
        for j in i + 1..links.len() {
            if count_crossings(&[links[i].clone(), links[j].clone()]) > 0 {
                pairs.insert((i, j));
            }
        }
    }
    pairs
}

impl Rope {
    fn new(link: &[Point]) -> Self {
        let points = resample(link, STEP);
        let held = ((START_RUN / STEP).ceil() as usize + 1, (END_RUN / STEP).ceil() as usize + 1);
        Self { points, held }
    }

    fn advance(&mut self, obstacles: &[Rect], neighbours: &[&Stretch]) {
        let count = self.points.len();
        let (first, last) = (self.held.0, count.saturating_sub(self.held.1));
        if last < first + 2 {
            return;
        }
        let mut target: Vec<Point> = self.points[first..last].to_vec();
        for point in &mut target {
            for obstacle in obstacles {
                *point = pushed_out(*point, obstacle.inflate(NODE_CLEARANCE));
            }
            let mut push = Point::default();
            let near = neighbours.iter().filter(|stretch| stretch.bounds.contains(*point));
            for other in near.flat_map(|stretch| &stretch.points) {
                let distance = point.distance(*other);
                if distance < ROPE_CLEARANCE && distance > 1e-6 {
                    let strength = 0.12 * (ROPE_CLEARANCE - distance) / distance;
                    push.x += (point.x - other.x) * strength;
                    push.y += (point.y - other.y) * strength;
                }
            }
            point.x += push.x;
            point.y += push.y;
        }
        let ends = [self.points[first - 2], self.points[first - 1], self.points[last], self.points[last + 1]];
        let xs = solve(&target.iter().map(|p| p.x).collect::<Vec<_>>(), ends.map(|p| p.x));
        let ys = solve(&target.iter().map(|p| p.y).collect::<Vec<_>>(), ends.map(|p| p.y));
        for (point, (x, y)) in self.points[first..last].iter_mut().zip(xs.into_iter().zip(ys)) {
            *point = Point::new(x, y);
        }
    }
}

/// Moves a point out of a rectangle by its nearest side, a fraction of the way at a time.
fn pushed_out(point: Point, rect: Rect) -> Point {
    let depths = [point.x - rect.x, rect.right() - point.x, point.y - rect.y, rect.bottom() - point.y];
    let depth = depths.into_iter().fold(f64::INFINITY, f64::min);
    if depth <= 0.0 {
        return point;
    }
    let push = 0.6 * depth;
    if depth == depths[0] {
        Point::new(point.x - push, point.y)
    } else if depth == depths[1] {
        Point::new(point.x + push, point.y)
    } else if depth == depths[2] {
        Point::new(point.x, point.y - push)
    } else {
        Point::new(point.x, point.y + push)
    }
}

/// One implicit step: solves the pentadiagonal system of tension, stiffness and inertia with the two
/// points on each side held in place. `LDLᵀ` factorisation, linear in the number of points.
fn solve(target: &[f64], ends: [f64; 4]) -> Vec<f64> {
    let n = target.len();
    let near = -TENSION - 4.0 * STIFFNESS;
    let far = STIFFNESS;
    let middle = 2.0 * TENSION + 6.0 * STIFFNESS + INERTIA;

    let mut right: Vec<f64> = target.iter().map(|value| INERTIA * value).collect();
    right[0] -= far * ends[0] + near * ends[1];
    right[1] -= far * ends[1];
    right[n - 1] -= far * ends[3] + near * ends[2];
    right[n - 2] -= far * ends[2];

    let (mut d, mut l1, mut l2) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for i in 0..n {
        if i >= 2 {
            l2[i] = far / d[i - 2];
        }
        if i >= 1 {
            let carried = if i >= 2 { l2[i] * d[i - 2] * l1[i - 1] } else { 0.0 };
            l1[i] = (near - carried) / d[i - 1];
        }
        d[i] = middle;
        if i >= 1 {
            d[i] -= l1[i] * l1[i] * d[i - 1];
        }
        if i >= 2 {
            d[i] -= l2[i] * l2[i] * d[i - 2];
        }
    }
    for i in 1..n {
        right[i] -= l1[i] * right[i - 1];
        if i >= 2 {
            right[i] -= l2[i] * right[i - 2];
        }
    }
    for i in 0..n {
        right[i] /= d[i];
    }
    for i in (0..n - 1).rev() {
        right[i] -= l1[i + 1] * right[i + 1];
        if i + 2 < n {
            right[i] -= l2[i + 2] * right[i + 2];
        }
    }
    right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_rope_is_at_rest() {
        let line: Vec<f64> = (0..10).map(f64::from).collect();
        let solved = solve(&line[2..8], [line[0], line[1], line[8], line[9]]);
        for (solved, expected) in solved.iter().zip(&line[2..8]) {
            assert!((solved - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn a_rope_goes_around_a_node() {
        let node = Rect::new(80.0, -10.0, 60.0, 60.0);
        let link = [Point::new(0.0, 0.0), Point::new(40.0, 0.0), Point::new(40.0, 90.0), Point::new(240.0, 90.0)];
        let curves = relax(&[link.to_vec()], &[node]);
        let curve = curves[0].as_ref().expect("the rope relaxes");
        assert!(!node.inflate(5.0).hit_by_line(curve));
    }
}
