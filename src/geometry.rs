//! Points, rectangles and polylines, in SVG units.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// Distance to the nearest point of the segment `a`-`b`.
    pub fn distance_to_segment(self, a: Point, b: Point) -> f64 {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let along = ((self.x - a.x) * dx + (self.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-9);
        self.distance(a.lerp(b, along.clamp(0.0, 1.0)))
    }

    pub fn lerp(self, other: Point, t: f64) -> Point {
        Point::new(self.x + (other.x - self.x) * t, self.y + (other.y - self.y) * t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A side of an element, or a direction of travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Right,
    Left,
    Bottom,
    Top,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Right, Side::Left, Side::Bottom, Side::Top];

    pub fn step(self) -> (isize, isize) {
        match self {
            Side::Right => (1, 0),
            Side::Left => (-1, 0),
            Side::Bottom => (0, 1),
            Side::Top => (0, -1),
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Side::Right | Side::Left)
    }

    pub fn opposite(self) -> Side {
        match self {
            Side::Right => Side::Left,
            Side::Left => Side::Right,
            Side::Bottom => Side::Top,
            Side::Top => Side::Bottom,
        }
    }
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub fn centered(center: Point, width: f64, height: f64) -> Self {
        Self::new(center.x - width / 2.0, center.y - height / 2.0, width, height)
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn inflate(self, by: f64) -> Rect {
        Rect::new(self.x - by, self.y - by, self.width + 2.0 * by, self.height + 2.0 * by)
    }

    pub fn translate(self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    pub fn contains(self, point: Point) -> bool {
        point.x > self.x && point.x < self.right() && point.y > self.y && point.y < self.bottom()
    }

    /// The smallest rectangle around both.
    pub fn union(self, other: Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    pub fn overlaps(self, other: Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    /// Whether the segment `a`-`b` enters the rectangle (Liang-Barsky clipping).
    pub fn hit_by(self, a: Point, b: Point) -> bool {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for (delta, distance) in
            [(-dx, a.x - self.x), (dx, self.right() - a.x), (-dy, a.y - self.y), (dy, self.bottom() - a.y)]
        {
            if delta == 0.0 {
                if distance <= 0.0 {
                    return false;
                }
            } else if delta < 0.0 {
                enter = enter.max(distance / delta);
            } else {
                leave = leave.min(distance / delta);
            }
        }
        enter < leave
    }

    /// Whether any segment of the polyline enters the rectangle.
    pub fn hit_by_line(self, line: &[Point]) -> bool {
        line.windows(2).any(|pair| self.hit_by(pair[0], pair[1]))
    }
}

pub fn length(line: &[Point]) -> f64 {
    line.windows(2).map(|pair| pair[0].distance(pair[1])).sum()
}

/// Points every `step` along the line, both ends included.
/// The largest radius each corner of a line can take, up to `radius`. Two corners share the run between
/// them, and `end` is kept straight at both ends.
pub fn corner_radii(corners: &[Point], radius: f64, end: f64) -> Vec<f64> {
    let last = corners.len().saturating_sub(3);
    let radius_at = |(i, window): (usize, &[Point])| {
        let (incoming, outgoing) = (window[0].distance(window[1]), window[1].distance(window[2]));
        let entry = if i == 0 { incoming - end } else { incoming / 2.0 };
        let exit = if i == last { outgoing - end } else { outgoing / 2.0 };
        radius.min(entry).min(exit).max(0.0)
    };
    corners.windows(3).enumerate().map(radius_at).collect()
}

/// The same line with its corners rounded, as short chords.
pub fn rounded(corners: &[Point], radii: &[f64]) -> Vec<Point> {
    const CHORDS: i32 = 5;
    let mut line = vec![corners[0]];
    for (window, &radius) in corners.windows(3).zip(radii) {
        let (before, corner, after) = (window[0], window[1], window[2]);
        let start = corner.lerp(before, radius / before.distance(corner).max(1e-9));
        let end = corner.lerp(after, radius / after.distance(corner).max(1e-9));
        // The center of the arc closes the square made by the corner and both tangent points.
        let center = Point::new(start.x + end.x - corner.x, start.y + end.y - corner.y);
        line.extend((0..=CHORDS).map(|i| {
            let (sin, cos) = (f64::from(i) / f64::from(CHORDS) * std::f64::consts::FRAC_PI_2).sin_cos();
            let along = |start: f64, end: f64, center: f64| center + (start - center) * cos + (end - center) * sin;
            Point::new(along(start.x, end.x, center.x), along(start.y, end.y, center.y))
        }));
    }
    line.push(corners[corners.len() - 1]);
    line.dedup();
    line
}

pub fn resample(line: &[Point], step: f64) -> Vec<Point> {
    let total = length(line);
    let count = (total / step).ceil().max(1.0) as usize;
    let mut points = Vec::with_capacity(count + 1);
    let mut segment = 0;
    let mut walked = 0.0;
    for i in 0..count {
        let target = total * i as f64 / count as f64;
        while segment + 2 < line.len() && walked + line[segment].distance(line[segment + 1]) < target {
            walked += line[segment].distance(line[segment + 1]);
            segment += 1;
        }
        let span = line[segment].distance(line[segment + 1]);
        let t = if span == 0.0 { 0.0 } else { (target - walked) / span };
        points.push(line[segment].lerp(line[segment + 1], t));
    }
    points.push(line[line.len() - 1]);
    points
}

/// The point where two segments cross, end points excluded.
pub fn crossing(a: (Point, Point), b: (Point, Point)) -> Option<Point> {
    let (rx, ry) = (a.1.x - a.0.x, a.1.y - a.0.y);
    let (sx, sy) = (b.1.x - b.0.x, b.1.y - b.0.y);
    let denominator = rx * sy - ry * sx;
    if denominator.abs() < 1e-9 {
        return None;
    }
    let (qx, qy) = (b.0.x - a.0.x, b.0.y - a.0.y);
    let t = (qx * sy - qy * sx) / denominator;
    let u = (qx * ry - qy * rx) / denominator;
    let inside = 1e-6..1.0 - 1e-6;
    (inside.contains(&t) && inside.contains(&u)).then(|| a.0.lerp(a.1, t))
}
