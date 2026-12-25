//! SVG output: a small writer, and the marks shared by every kind of diagram.

use std::collections::BTreeSet;
use std::fmt::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::delta;
use crate::geometry::{Point, Rect, Size, corner_radii, length};
use crate::icons::{self, Icon};
use crate::model::{Change, Diagram, Stroke};
use crate::shapes::ceil8;
use crate::text::{self, FONT_FAMILY, Fonts, LABEL, SUBTITLE, Style, TITLE, Weight};
use crate::theme::{Theme, is_light};
use crate::words::Language;

pub const MARGIN: f64 = 48.0;
pub const OUTLINE_WIDTH: f64 = 1.75;
pub const LINK_WIDTH: f64 = 2.75;
pub const HEAD_LENGTH: u32 = 14;
/// The shaft stops under the arrowhead.
pub const HEAD_NOTCH: f64 = 11.0;
/// Straight run between a corner and the end of a shaft.
pub const END_RUN: f64 = 8.0;
const DASH: f64 = 9.0;
const DASH_PERIOD: f64 = 17.0;
/// First row of the diagram under a one line title.
const HEADER: f64 = 128.0;
const NARROWEST_HEADER: f64 = 720.0;
/// What the figure of a drawing is.
const MEANING: Style = Style { size: 18.0, weight: Weight::SemiBold, line_height: 24.0 };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// A part of a line of text, in its own style.
#[derive(Debug, Clone)]
pub struct Run<'t> {
    pub text: String,
    pub style: Style,
    pub color: &'t str,
}

/// What an entry of the legend explains.
#[derive(Debug, Clone, Copy)]
enum Sample {
    Highlight,
    Dashed,
    Change(Change),
    Own(fn(&mut Canvas, Point)),
}

/// A sign that a kind explains itself, and what it means.
#[derive(Debug, Clone, Copy)]
pub struct Sign<'a> {
    /// From the middle of its left side, in a box of [`SIGN_WIDTH`].
    pub draw: fn(&mut Canvas, Point),
    pub meaning: &'a str,
}

pub const SIGN_WIDTH: f64 = 32.0;

/// What a drawing says first, on the right of its title: a quantity or a date, and what it is.
#[derive(Debug, Clone, Copy)]
pub struct Figure<'a> {
    pub value: &'a str,
    pub meaning: &'a str,
}

/// Its widest meaning on one line, and the space on its left.
const FIGURE_LIMIT: f64 = 320.0;
const FIGURE_GAP: f64 = 40.0;

impl Sample {
    /// Space it takes, up to its meaning.
    fn width(self) -> f64 {
        match self {
            Self::Highlight => 40.0,
            Self::Dashed => 72.0,
            Self::Change(_) => 30.0,
            Self::Own(_) => SIGN_WIDTH + 10.0,
        }
    }
}

/// What the legend of a diagram explains, and its meaning.
fn legend_entries(diagram: &Diagram) -> Vec<(Sample, &str)> {
    let legend = &diagram.legend;
    let words = diagram.language.words();
    let changes = delta::legend(diagram).into_iter().map(|change| (Sample::Change(change), Some(words.change(change))));
    let written = [(Sample::Highlight, legend.highlight.as_deref()), (Sample::Dashed, legend.dashed.as_deref())];
    changes.chain(written).filter_map(|(sample, meaning)| Some((sample, meaning?))).collect()
}

/// The legend is written like the labels.
fn legend_style(diagram: &Diagram) -> Style {
    if diagram.delta { text::label(diagram.crowding()) } else { LABEL }
}

/// Collects the elements of a drawing, in painting order.
pub struct Canvas<'a> {
    pub theme: &'a Theme,
    pub fonts: &'a Fonts,
    body: String,
    weights: BTreeSet<Weight>,
}

impl<'a> Canvas<'a> {
    pub fn new(theme: &'a Theme, fonts: &'a Fonts) -> Self {
        Self { theme, fonts, body: String::new(), weights: BTreeSet::new() }
    }

    pub fn rect(&mut self, rect: Rect, radius: f64, fill: &str, stroke: Option<(&str, f64)>) {
        let _ = write!(
            self.body,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{fill}""#,
            num(rect.x),
            num(rect.y),
            num(rect.width),
            num(rect.height),
            num(radius)
        );
        self.stroke(stroke);
        self.body.push_str("/>\n");
    }

    /// The outline of an AWS group.
    pub fn frame(&mut self, rect: Rect, color: &str, stroke: Stroke) {
        let dash = match stroke {
            Stroke::Solid => "",
            Stroke::Dashed => r#" stroke-dasharray="9 7""#,
            Stroke::Dotted => r#" stroke-dasharray="3 6""#,
        };
        let _ = writeln!(
            self.body,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{color}" stroke-width="2.25"{dash}/>"#,
            num(rect.x),
            num(rect.y),
            num(rect.width),
            num(rect.height)
        );
    }

    /// An ellipse, whose `area` is the rectangle around it.
    pub fn ellipse(&mut self, area: Rect, fill: &str) {
        let Point { x, y } = area.center();
        let _ = writeln!(
            self.body,
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}"/>"#,
            num(x),
            num(y),
            num(area.width / 2.0),
            num(area.height / 2.0)
        );
    }

    pub fn path(&mut self, data: &str, fill: &str, stroke: Option<(&str, f64)>) {
        let _ = write!(self.body, r#"<path d="{data}" fill="{fill}""#);
        self.stroke(stroke);
        self.body.push_str("/>\n");
    }

    /// A line of dashes, with their length and the space between them.
    pub fn dashes(&mut self, data: &str, color: &str, width: f64, (dash, space): (f64, f64)) {
        let (width, dash, space) = (num(width), num(dash), num(space));
        let paint = format!(r#"fill="none" stroke="{color}" stroke-width="{width}" stroke-dasharray="{dash} {space}""#);
        let _ = writeln!(self.body, r#"<path d="{data}" {paint}/>"#);
    }

    /// A shape that lets the ones under it be seen, or a line when it has a `width`. A browser shows its `title` under the
    /// pointer.
    pub fn veil(&mut self, data: &str, (color, opacity): (&str, f64), width: Option<f64>, title: &str) {
        let paint = match width {
            Some(width) => format!(r#"fill="none" stroke="{color}" stroke-width="{}""#, num(width)),
            None => format!(r#"fill="{color}""#),
        };
        let (opacity, title) = (num(opacity), escape(title));
        let _ = writeln!(self.body, r#"<path d="{data}" {paint} opacity="{opacity}"><title>{title}</title></path>"#);
    }

    /// What `draw` draws, with a `title` that a browser shows under the pointer.
    pub fn explained(&mut self, title: Option<&str>, draw: impl FnOnce(&mut Self)) {
        let Some(title) = title else { return draw(self) };
        let _ = writeln!(self.body, "<g><title>{}</title>", escape(title));
        draw(self);
        self.body.push_str("</g>\n");
    }

    fn stroke(&mut self, stroke: Option<(&str, f64)>) {
        if let Some((color, width)) = stroke {
            let _ = write!(self.body, r#" stroke="{color}" stroke-width="{}""#, num(width));
        }
    }

    /// A short straight stroke with square ends, used to interrupt what lies underneath.
    pub fn gap(&mut self, a: Point, b: Point, color: &str, width: f64) {
        let _ = writeln!(
            self.body,
            r#"<path d="M{} {}L{} {}" stroke="{color}" stroke-width="{}" stroke-linecap="butt"/>"#,
            num(a.x),
            num(a.y),
            num(b.x),
            num(b.y),
            num(width)
        );
    }

    /// Writes a line of text. `at` is on the baseline.
    pub fn text(&mut self, text: &str, at: Point, style: Style, color: &str, anchor: Anchor) {
        let face = self.face(style);
        let anchor = match anchor {
            Anchor::Start => "",
            Anchor::Middle => r#" text-anchor="middle""#,
            Anchor::End => r#" text-anchor="end""#,
        };
        let _ = writeln!(
            self.body,
            r#"<text x="{}" y="{}" {face} fill="{color}"{anchor}>{}</text>"#,
            num(at.x),
            num(at.y),
            escape(text)
        );
    }

    /// Writes a line made of several parts, one after the other.
    pub fn runs(&mut self, runs: &[Run], at: Point) {
        if let [Run { text, style, color }] = runs {
            return self.text(text, at, *style, color, Anchor::Start);
        }
        let _ = write!(self.body, r#"<text x="{}" y="{}" xml:space="preserve">"#, num(at.x), num(at.y));
        for Run { text, style, color } in runs {
            let face = self.face(*style);
            let _ = write!(self.body, r#"<tspan {face} fill="{color}">{}</tspan>"#, escape(text));
        }
        self.body.push_str("</text>\n");
    }

    /// The attributes of a style, whose font goes in the document.
    fn face(&mut self, style: Style) -> String {
        self.weights.insert(style.weight);
        let italic = if style.weight.is_italic() { r#" font-style="italic""# } else { "" };
        format!(r#"font-size="{}" font-weight="{}"{italic}"#, num(style.size), style.weight.css())
    }

    /// Writes lines one under the other and returns the baseline that would come next.
    pub fn lines(&mut self, lines: &[String], mut at: Point, style: Style, color: &str, anchor: Anchor) -> f64 {
        for line in lines {
            self.text(line, at, style, color, anchor);
            at.y += style.line_height;
        }
        at.y
    }

    pub fn icon(&mut self, name: &str, center: Point, size: f64, color: &str) {
        let (x, y) = (num(center.x - size / 2.0), num(center.y - size / 2.0));
        // Light strokes mean a dark background, whether it comes from the theme or from a highlighted box.
        let icon = if is_light(color) { icons::find_on_dark(name) } else { icons::find(name) };
        let _ = match icon.expect("the parser checks icon names") {
            Icon::Line(shapes) => writeln!(
                self.body,
                r#"<g transform="translate({x} {y}) scale({})" fill="none" stroke="{color}" stroke-width="1.75">{shapes}</g>"#,
                num(size / 24.0)
            ),
            Icon::Colored { shapes, size: grid } => writeln!(
                self.body,
                r#"<svg x="{x}" y="{y}" width="{size}" height="{size}" viewBox="0 0 {grid} {grid}">{shapes}</svg>"#
            ),
        };
    }

    /// Draws a link along `line`, whose corners are already shaped in `outline`.
    pub fn link(&mut self, link: &Link) {
        self.link_in(link, &self.theme.link, LINK_WIDTH);
    }

    pub fn link_in(&mut self, link: &Link, color: &str, width: f64) {
        let pattern = match dashes(link.length).filter(|_| link.dashed) {
            _ if !link.cuts.is_empty() => link.pattern(),
            Some((_, gap)) => format!("{DASH} {}", num(gap)),
            None => String::new(),
        };
        let dash = if pattern.is_empty() { pattern } else { format!(r#" stroke-dasharray="{pattern}""#) };
        let _ = writeln!(
            self.body,
            r#"<path d="{}" fill="none" stroke="{color}" stroke-width="{}"{dash}/>"#,
            link.data,
            num(width)
        );
        for (tip, direction) in &link.heads {
            if link.open {
                let _ = writeln!(
                    self.body,
                    r#"<path d="M-13 -7L0 0L-13 7" transform="translate({} {}) rotate({})" fill="none" stroke="{color}" stroke-width="{}"/>"#,
                    num(tip.x),
                    num(tip.y),
                    num(direction.to_degrees()),
                    num(LINK_WIDTH)
                );
                continue;
            }
            let _ = writeln!(
                self.body,
                r#"<path d="M0 0L-13 6.5Q-14.5 7 -14 5.5L-12 0L-14 -5.5Q-14.5 -7 -13 -6.5Z" transform="translate({} {}) rotate({})" fill="{color}"/>"#,
                num(tip.x),
                num(tip.y),
                num(direction.to_degrees())
            );
        }
    }

    /// A symbol drawn around its tip, which points at `angle` degrees.
    pub fn symbol(&mut self, data: &str, tip: Point, angle: f64, fill: &str, (color, width): (&str, f64)) {
        let _ = writeln!(
            self.body,
            r#"<path d="{data}" transform="translate({} {}) rotate({})" fill="{fill}" stroke="{color}" stroke-width="{}"/>"#,
            num(tip.x),
            num(tip.y),
            num(angle),
            num(width)
        );
    }

    /// Title, subtitle and legend. Returns the width of the drawing and where its content starts.
    pub fn header(&mut self, diagram: &Diagram, content: f64) -> (f64, f64) {
        self.header_with(diagram, content, &legend_entries(diagram), None)
    }

    /// The same, where the legend explains these signs and nothing else.
    pub fn header_of(&mut self, diagram: &Diagram, content: f64, signs: &[Sign], figure: Option<Figure>) -> (f64, f64) {
        let entries: Vec<_> = signs.iter().map(|sign| (Sample::Own(sign.draw), sign.meaning)).collect();
        self.header_with(diagram, content, &entries, figure)
    }

    fn header_with(
        &mut self,
        diagram: &Diagram,
        content: f64,
        entries: &[(Sample, &str)],
        figure: Option<Figure>,
    ) -> (f64, f64) {
        let meaning = figure.map(|figure| self.fonts.wrap(figure.meaning, MEANING, FIGURE_LIMIT)).unwrap_or_default();
        let reserved = figure.map_or(0.0, |figure| {
            FIGURE_GAP + self.fonts.width(figure.value, TITLE).max(self.fonts.widest(&meaning, MEANING))
        });
        let limit = content.max(NARROWEST_HEADER) - reserved;
        let title = self.fonts.wrap(&diagram.title, TITLE, limit);
        let subtitle = diagram.subtitle.as_deref().map(|s| self.fonts.wrap(s, SUBTITLE, limit)).unwrap_or_default();
        let style = legend_style(diagram);
        let widths: Vec<f64> = (entries.iter())
            .map(|(sample, meaning)| sample.width() + (self.fonts.width(meaning, style) / 2.0).ceil() * 2.0)
            .collect();
        let legend = widths.iter().sum::<f64>() + 32.0 * entries.len().saturating_sub(1) as f64;
        let title_width = self.fonts.widest(&title, TITLE);
        let titles = title_width.max(self.fonts.widest(&subtitle, SUBTITLE)) + reserved;
        let inner = ceil8(content.max(titles).max(legend));
        let width = inner + 2.0 * MARGIN;

        let theme = self.theme;
        self.lines(&title, Point::new(MARGIN, 76.0), TITLE, &theme.ink, Anchor::Start);
        let mut shift = TITLE.line_height * (title.len() - 1) as f64;
        self.lines(&subtitle, Point::new(MARGIN, 112.0 + shift), SUBTITLE, &theme.secondary, Anchor::Start);
        if !subtitle.is_empty() {
            shift += 32.0 + SUBTITLE.line_height * (subtitle.len() - 1) as f64;
        }
        if let Some(figure) = figure {
            let right = width - MARGIN;
            self.text(figure.value, Point::new(right, 76.0), TITLE, &theme.accent, Anchor::End);
            let next = self.lines(&meaning, Point::new(right, 106.0), MEANING, &theme.ink, Anchor::End);
            shift = shift.max(next - MEANING.line_height - 106.0);
        }
        if !entries.is_empty() {
            let beside = figure.is_none() && title_width + 40.0 + legend <= inner;
            let mut at =
                if beside { Point::new(width - MARGIN - legend, 64.0) } else { Point::new(MARGIN, 112.0 + shift) };
            shift += if beside { 0.0 } else { 40.0 };
            for (&(sample, meaning), width) in entries.iter().zip(widths) {
                self.legend_entry(sample, meaning, at, style);
                at.x += width + 32.0;
            }
        }
        (width, HEADER + shift)
    }

    fn legend_entry(&mut self, sample: Sample, meaning: &str, at: Point, style: Style) {
        let theme = self.theme;
        match sample {
            Sample::Highlight => self.rect(Rect::new(at.x, at.y - 9.0, 28.0, 18.0), 6.0, &theme.accent, None),
            Sample::Dashed => {
                let tip = Point::new(at.x + 54.0, at.y);
                self.link(&Link::angular(&[at, tip], 0.0, true, false));
            }
            Sample::Own(draw) => draw(self, at),
            Sample::Change(change) => delta::draw_sign(self, change, Point::new(at.x + 11.0, at.y), 11.0),
        }
        self.text(meaning, Point::new(at.x + sample.width(), at.y + 6.0), style, &theme.ink, Anchor::Start);
    }

    /// Wraps everything drawn so far into a standalone document.
    pub fn finish(self, diagram: &Diagram, size: Size) -> String {
        let (width, height) = (num(size.width), num(size.height));
        // For what reads the texts aloud. Without the option, nothing says which language they are in.
        let language = if diagram.language == Language::French { " lang=\"fr\"" } else { "" };
        let mut out = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{FONT_FAMILY}, sans-serif" stroke-linecap="round" stroke-linejoin="round" role="img" aria-labelledby="title"{language}>"#
        );
        let _ = writeln!(out, "\n<title id=\"title\">{}</title>", escape(&diagram.title));
        if let Some(subtitle) = &diagram.subtitle {
            let _ = writeln!(out, "<desc>{}</desc>", escape(subtitle));
        }
        out.push_str("<style>");
        for weight in &self.weights {
            let _ = write!(
                out,
                "@font-face{{font-family:{FONT_FAMILY};font-weight:{}{};src:url(data:font/woff2;base64,{}) format(\"woff2\")}}",
                weight.css(),
                if weight.is_italic() { ";font-style:italic" } else { "" },
                STANDARD.encode(weight.woff2())
            );
        }
        let _ = writeln!(out, "</style>\n<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", self.theme.canvas);
        out.push_str(&self.body);
        out.push_str("</svg>\n");
        out
    }
}

/// The geometry of a drawn link.
#[derive(Debug, Clone)]
pub struct Link {
    pub data: String,
    length: f64,
    dashed: bool,
    /// Tip and angle of each arrowhead.
    heads: Vec<(Point, f64)>,
    /// Heads made of two strokes, for a message that waits for no answer.
    open: bool,
    /// The parts hidden under another link, from the start of the line and in order.
    cuts: Vec<(f64, f64)>,
}

impl Link {
    /// Straight lines joined by quarter circles of at most `radius`.
    pub fn angular(corners: &[Point], radius: f64, dashed: bool, both_ways: bool) -> Link {
        let (data, length) = bent(&shaft(corners, both_ways), radius, END_RUN);
        Link { data, length, dashed, heads: heads(corners, both_ways), open: false, cuts: Vec::new() }
    }

    /// The same line with an open arrowhead.
    pub fn sent(corners: &[Point], radius: f64) -> Link {
        let (data, length) = bent(corners, radius, END_RUN);
        Link { data, length, dashed: false, heads: heads(corners, false), open: true, cuts: Vec::new() }
    }

    /// The same line without any arrowhead, kept straight over `end` at both ends.
    pub fn plain(corners: &[Point], radius: f64, end: f64) -> Link {
        let (data, length) = bent(corners, radius, end);
        Link { data, length, dashed: false, heads: Vec::new(), open: false, cuts: Vec::new() }
    }

    /// The same line, dashed or not.
    pub fn dashed(self, dashed: bool) -> Link {
        Link { dashed, ..self }
    }

    /// The same line, hidden `reach` before and after each of these distances from its start.
    pub fn interrupted(self, mut at: Vec<f64>, reach: f64) -> Link {
        at.sort_by(f64::total_cmp);
        let mut cuts: Vec<(f64, f64)> = Vec::new();
        for (start, end) in at.into_iter().map(|at| ((at - reach).max(0.0), (at + reach).min(self.length))) {
            match cuts.last_mut() {
                // Nothing shorter than a dash is left between two of them.
                Some(last) if start - last.1 < DASH => last.1 = end,
                _ => cuts.push((start, end)),
            }
        }
        Link { cuts, ..self }
    }

    /// The dashes and the gaps of the line, in turn. Each visible part has ink at both ends.
    fn pattern(&self) -> String {
        let mut pattern: Vec<f64> = Vec::new();
        let mut start = 0.0;
        for (stop, next) in self.cuts.iter().copied().chain([(self.length, self.length)]) {
            let length = stop - start;
            match dashes(length).filter(|_| self.dashed) {
                Some((count, gap)) => {
                    (1..count).for_each(|_| pattern.extend([DASH, gap]));
                    pattern.push(DASH);
                }
                None => pattern.push(length),
            }
            pattern.push(next - stop);
            start = next;
        }
        pattern.pop();
        pattern.into_iter().map(num).collect::<Vec<_>>().join(" ")
    }

    /// A smooth curve through close points.
    pub fn curve(points: &[Point], dashed: bool, both_ways: bool) -> Link {
        const STRIDE: usize = 4;
        let heads = heads(points, both_ways);
        let points = shaft(points, both_ways);
        let last = points.len() - 1;
        let tangent = |i: usize| {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(last)]);
            let distance = a.distance(b).max(1e-9);
            Point::new((b.x - a.x) / distance, (b.y - a.y) / distance)
        };
        let mut knots: Vec<usize> = (0..=last).step_by(STRIDE).collect();
        if knots.last() != Some(&last) {
            if knots.len() > 1 && last - knots[knots.len() - 1] < STRIDE / 2 {
                knots.pop();
            }
            knots.push(last);
        }
        let mut data = format!("M{}", pair(points[0]));
        for knot in knots.windows(2) {
            let (a, b) = (points[knot[0]], points[knot[1]]);
            let handle = length(&points[knot[0]..=knot[1]]) / 3.0;
            let (ta, tb) = (tangent(knot[0]), tangent(knot[1]));
            let first = Point::new(a.x + ta.x * handle, a.y + ta.y * handle);
            let second = Point::new(b.x - tb.x * handle, b.y - tb.y * handle);
            let _ = write!(data, "C{} {} {}", pair(first), pair(second), pair(b));
        }
        Link { data, length: length(&points), dashed, heads, open: false, cuts: Vec::new() }
    }
}

/// The path of a line whose corners are rounded, and its length.
fn bent(points: &[Point], radius: f64, end: f64) -> (String, f64) {
    let mut data = format!("M{}", pair(points[0]));
    let mut total = length(points);
    for (window, radius) in points.windows(3).zip(corner_radii(points, radius, end)) {
        let (before, corner, after) = (window[0], window[1], window[2]);
        let (incoming, outgoing) = (before.distance(corner), corner.distance(after));
        let start = corner.lerp(before, radius / incoming);
        let stop = corner.lerp(after, radius / outgoing);
        let turn = (corner.x - before.x) * (after.y - corner.y) - (corner.y - before.y) * (after.x - corner.x);
        let r = num(radius);
        let _ = write!(data, "L{}A{r} {r} 0 0 {} {}", pair(start), u8::from(turn > 0.0), pair(stop));
        total -= radius * (2.0 - std::f64::consts::FRAC_PI_2);
    }
    let _ = write!(data, "L{}", pair(points[points.len() - 1]));
    (data, total)
}

fn heads(line: &[Point], both_ways: bool) -> Vec<(Point, f64)> {
    let angle = |from: Point, to: Point| (to.y - from.y).atan2(to.x - from.x);
    let last = line.len() - 1;
    let mut heads = vec![(line[last], angle(line[last - 1], line[last]))];
    if both_ways {
        heads.push((line[0], angle(line[1], line[0])));
    }
    heads
}

/// The line without the part hidden by its arrowheads.
fn shaft(line: &[Point], both_ways: bool) -> Vec<Point> {
    let mut points = line.to_vec();
    trim_end(&mut points);
    if both_ways {
        points.reverse();
        trim_end(&mut points);
        points.reverse();
    }
    points
}

fn trim_end(points: &mut Vec<Point>) {
    let mut left = HEAD_NOTCH;
    while points.len() > 2 && points[points.len() - 1].distance(points[points.len() - 2]) <= left {
        let end = points.pop().expect("more than two points");
        left -= end.distance(points[points.len() - 1]);
    }
    let last = points.len() - 1;
    let distance = points[last].distance(points[last - 1]);
    points[last] = points[last].lerp(points[last - 1], (left / distance).min(0.9));
}

/// How many dashes fit in a length, and the gap between them, so that both ends of the line carry ink.
fn dashes(length: f64) -> Option<(usize, f64)> {
    let gaps = ((length - DASH) / DASH_PERIOD).round().max(1.0);
    (length >= 2.0 * DASH + 4.0).then(|| (gaps as usize + 1, (length - DASH * (gaps + 1.0)) / gaps))
}

fn pair(point: Point) -> String {
    format!("{} {}", num(point.x), num(point.y))
}

/// Shortest writing of a coordinate, to a hundredth.
pub fn num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    // Avoids "-0".
    format!("{}", if rounded == 0.0 { 0.0 } else { rounded })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_are_spread_between_the_crossings() {
        let line = [Point::new(0.0, 0.0), Point::new(100.0, 0.0)];
        let link = |cuts: &[f64]| Link::plain(&line, 0.0, 0.0).dashed(true).interrupted(cuts.to_vec(), 10.0);
        assert_eq!(link(&[41.0]).pattern(), "9 13 9 20 9 11 9 11 9");
        // Two close crossings leave nothing between them.
        assert_eq!(link(&[40.0, 62.0]).cuts, [(30.0, 72.0)]);
        // A solid line stays whole on both sides.
        assert_eq!(link(&[50.0]).dashed(false).pattern(), "40 20 40");
    }
}
