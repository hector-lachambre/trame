//! What several suites share: random choices, and a look at the drawings that knows nothing about the compiler.

#![allow(dead_code)]

use std::ops::Range;
use std::path::Path;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, FontdbResolver, Group, Node, Paint, Resolvers, Tree, fontdb::Database};
use trame::{Options, compile};

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as usize
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

type Color = [u8; 3];

/// A line of text, as a browser would draw it.
pub struct Text {
    pub content: String,
    /// The box of its ink.
    pub area: usvg::Rect,
    pub color: Color,
}

impl Text {
    pub fn touches(&self, other: &Text) -> bool {
        let (a, b) = (self.area, other.area);
        a.left() < b.right() && b.left() < a.right() && a.top() < b.bottom() && b.top() < a.bottom()
    }
}

fn read(svg: &str) -> Tree {
    let fonts = FontdbResolver::new(|| {
        let mut fonts = Database::new();
        for weight in ["Regular", "Medium", "SemiBold", "MediumItalic", "SemiBoldItalic"] {
            fonts.load_font_file(format!("assets/fonts/Inter-{weight}.ttf")).unwrap();
        }
        fonts
    });
    let resolvers = Resolvers { font: &fonts, ..Resolvers::default() };
    Tree::from_str(svg, &usvg::Options::default(), &resolvers).unwrap()
}

pub fn texts(svg: &str) -> (usvg::Size, Vec<Text>) {
    let tree = read(svg);
    let mut texts = Vec::new();
    collect(tree.root(), &mut texts);
    (tree.size(), texts)
}

fn collect(group: &Group, texts: &mut Vec<Text>) {
    for node in group.children() {
        match node {
            Node::Group(group) => collect(group, texts),
            Node::Text(text) => {
                let content = text.chunks().iter().map(|chunk| chunk.text()).collect();
                let fill = text.chunks()[0].spans()[0].fill().expect("a text has a colour");
                let Paint::Color(color) = fill.paint() else { panic!("a text has a plain colour") };
                let area = text.flattened().abs_bounding_box().expect("a text has some ink");
                texts.push(Text { content, area, color: [color.red, color.green, color.blue] });
            }
            _ => {}
        }
    }
}

/// The drawing without its texts.
fn background(svg: &str) -> Pixmap {
    let mut bare = String::new();
    let mut rest = svg;
    while let Some(start) = rest.find("<text") {
        bare.push_str(&rest[..start]);
        rest = rest[start..].split_once("</text>").expect("a text is closed").1;
    }
    bare.push_str(rest);
    let tree = read(&bare);
    let size = tree.size().to_int_size();
    let mut pixels = Pixmap::new(size.width(), size.height()).unwrap();
    resvg::render(&tree, Transform::identity(), &mut pixels.as_mut());
    pixels
}

fn contrast(a: Color, b: Color) -> f64 {
    let light = |channel: u8| {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let luminance = |[r, g, b]: Color| 0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b);
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Everything that makes a text hard to read: it leaves the page, touches another one, has something behind it or not
/// enough contrast. In a comparison, a line goes through the texts that are removed.
pub fn unreadable(svg: &str, is_comparison: bool) -> Vec<String> {
    let (size, texts) = texts(svg);
    let pixels = background(svg);
    let mut found = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let Text { content, area, color } = text;
        if area.left() < 0.0 || area.top() < 0.0 || area.right() > size.width() || area.bottom() > size.height() {
            found.push(format!("`{content}` leaves the page"));
            continue;
        }
        for other in texts[..index].iter().filter(|other| text.touches(other)) {
            found.push(format!("`{content}` touches `{}`", other.content));
        }
        let at = |x: u32, y: u32| {
            let pixel = pixels.pixel(x.min(pixels.width() - 1), y.min(pixels.height() - 1)).unwrap().demultiply();
            [pixel.red(), pixel.green(), pixel.blue()]
        };
        let (left, right) = (area.left().ceil() as u32, area.right().floor() as u32);
        let (top, bottom) = (area.top().ceil() as u32, area.bottom().floor() as u32);
        let behind = at(left, top);
        // The shades of the columns of a schedule are so pale that a text can go over their sides.
        let differs = |a: Color| contrast(a, behind) > 1.15;
        let is_stained = |y: &u32| (left..right).any(|x| differs(at(x, *y)));
        let stained: Vec<u32> = (top..bottom).filter(is_stained).collect();
        let is_struck =
            |rows: &[u32]| rows.len() <= 4 && rows.iter().all(|&y| (left..right).all(|x| differs(at(x, y))));
        if !stained.is_empty() && !(is_comparison && is_struck(&stained)) {
            found.push(format!("something is drawn behind `{content}` at {left}, {}", stained[0]));
        }
        let contrast = contrast(*color, behind);
        if contrast < 4.5 {
            found.push(format!("`{content}` has a contrast of {contrast:.2}"));
        }
    }
    found
}

/// The drawing of a source that is right, or what is wrong with it.
pub fn drawn(source: &str) -> Result<String, String> {
    let compiled = compile(source, Path::new("."), &Options::default());
    let svg = compiled.map_err(|error| format!("{}\n{source}", error.render("random.trame", source)))?.svg;
    let is_comparison = source.split(']').next().is_some_and(|header| header.contains("delta"));
    let problems = unreadable(&svg, is_comparison);
    if problems.is_empty() { Ok(svg) } else { Err(format!("{}\n{source}", problems.join("\n"))) }
}

/// The rows and the columns that each set of elements covers in a grid.
pub fn spans(grid: &str, sets: &[&[&str]]) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let rows: Vec<Vec<&str>> =
        grid.lines().filter(|line| line.starts_with("  ")).map(|line| line.split_whitespace().collect()).collect();
    let cells = |set: &&[&str]| {
        let set = set.to_vec();
        let named = move |(_, name): &(usize, &&str)| set.contains(*name);
        let cells = rows.iter().enumerate().flat_map(move |(y, row)| {
            let found: Vec<_> = row.iter().enumerate().filter(&named).map(|(x, _)| (x, y)).collect();
            found
        });
        cells.collect::<Vec<_>>()
    };
    let span = |values: Vec<usize>| *values.iter().min().unwrap()..values.iter().max().unwrap() + 1;
    let along = |pick: fn(&(usize, usize)) -> usize| {
        sets.iter().map(|set| span(cells(set).iter().map(pick).collect())).collect::<Vec<_>>()
    };
    (along(|cell| cell.1), along(|cell| cell.0))
}

pub fn in_order(spans: &[Range<usize>]) -> bool {
    spans.windows(2).all(|pair| pair[0].end <= pair[1].start)
}
