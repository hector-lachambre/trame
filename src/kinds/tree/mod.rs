//! Trees: a hierarchy where each element has one parent, which holds it between its braces.
//!
//! An element that holds others is a box. A leaf is a text without an outline, in a list beside a trunk or in a column,
//! so that a wide tree never becomes a flat strip.

mod content;
mod down;
mod fork;
mod right;

use super::Kind;
use crate::delta;
use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::{Point, Rect, Size};
use crate::grammar::*;
use crate::graph::Flow;
use crate::model::{Change, Diagram, Node, NodeId, Role};
use crate::parser::Builder;
use crate::shapes::ceil8;
use crate::svg::{Canvas, LINK_WIDTH, Link, MARGIN};
use crate::text::Fonts;
use crate::theme::Theme;

use content::Content;
use fork::Piece;

pub static KIND: Kind = Kind { name: "tree", grammar: GRAMMAR, render: Some(render), ..Kind::GRAPH };

const GRAMMAR: Grammar = Grammar {
    options: &[DELTA, DIRECTION, SUBTITLE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[element("node", Role::Step, Icon::None)]],
    link: None,
    is_nested: true,
    hints: &[
        ("->", "the braces say it: write an element between those of the one above it, `node a { node b }`"),
        ("group", "an element that holds others is a `node` too: `node sales \"Sales\" {`"),
        ("grid", "a tree has none: the braces decide where everything goes"),
    ],
    finish: check,
    ..Grammar::GRAPH
};

/// Widest page before the texts get too small.
const WIDEST: f64 = 1600.0;
/// Proportions of a page: wider than high at most, then higher than wide.
const FLATTEST: f64 = 2.25;
const TALLEST: f64 = 1.0;
/// What a page adds around the tree, with a title on one line.
const AROUND: Size = Size { width: 2.0 * MARGIN, height: 176.0 };
/// A tree with more levels than this reads better from left to right.
const LEVELS_DOWN: usize = 3;

/// A tree has a single root, and a text for each element: a link to nothing would mean nothing.
fn check(builder: &mut Builder) -> Result<()> {
    if let Some(node) = builder.diagram.nodes.iter().find(|node| node.title.trim().is_empty()) {
        return Err(Diagnostic::at(node.span, format!("the title of `{}` is empty", node.name))
            .help("write what it is, or remove the text to make a title from the name"));
    }
    let mut roots = builder.diagram.nodes.iter().filter(|node| node.holder.is_none());
    let (Some(first), Some(second)) = (roots.next(), roots.next()) else { return Ok(()) };
    let message = format!("a tree has one root, and `{}` already is", first.name);
    Err(Diagnostic::at(second.span, message).help(format!(
        "write `{}` between the braces of `{}`, or both in an element above them",
        second.name, first.name
    )))
}

/// Who holds whom. An element comes after the one that holds it, so the first one is the root.
struct Tree<'a> {
    nodes: &'a [Node],
    children: Vec<Vec<NodeId>>,
    depths: Vec<usize>,
}

impl<'a> Tree<'a> {
    fn new(nodes: &'a [Node]) -> Self {
        let mut children = vec![Vec::new(); nodes.len()];
        let mut depths = vec![0; nodes.len()];
        for (id, node) in nodes.iter().enumerate() {
            if let Some(holder) = node.holder {
                children[holder].push(id);
                depths[id] = depths[holder] + 1;
            }
        }
        Self { nodes, children, depths }
    }

    fn is_leaf(&self, id: NodeId) -> bool {
        id > 0 && self.children[id].is_empty()
    }

    fn levels(&self) -> usize {
        self.depths.iter().max().map_or(0, |deepest| deepest + 1)
    }

    /// The largest value of the elements of each level that pass `is_counted`.
    fn largest(&self, is_counted: impl Fn(NodeId) -> bool, value: impl Fn(NodeId) -> f64) -> Vec<f64> {
        let mut largest = vec![0.0_f64; self.levels()];
        for id in (0..self.nodes.len()).filter(|&id| is_counted(id)) {
            largest[self.depths[id]] = largest[self.depths[id]].max(value(id));
        }
        largest
    }
}

/// How much room the texts and the boxes take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Usual,
    /// Smaller boxes that are closer to each other, for a tree that is too wide.
    Tight,
    /// With shorter lines too.
    Narrow,
}

/// The side that the lines of a text share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Start,
    Middle,
    End,
}

/// Where an element stands.
#[derive(Debug, Clone, Copy)]
struct Place {
    area: Rect,
    align: Align,
    /// What its icon, or the one of a neighbour in the same column, takes between the link and the text.
    icon_room: f64,
    /// Whether its description is a quantity in a column, on the line of its name.
    is_tabular: bool,
}

/// One way to draw a tree, from the origin.
struct Layout<'c> {
    contents: &'c [Content<'c>],
    places: Vec<Place>,
    pieces: Vec<Piece>,
    size: Size,
    flow: Flow,
    fit: Fit,
    /// Whether a trunk may look like an element that is not there.
    is_ambiguous: bool,
}

impl Layout<'_> {
    /// How far it is from a good page: too wide or badly proportioned, then ambiguous, then read in the less natural
    /// direction, then with less air, then with cut texts, then large.
    fn flaws(&self, natural: Flow) -> [i64; 6] {
        let (width, height) = (self.size.width + AROUND.width, self.size.height + AROUND.height);
        // Counted in steps, so that a few pixels never decide.
        let overflow = ((width - WIDEST).max(0.0) / 80.0).floor();
        let imbalance = (10.0 * (width / height - FLATTEST).max(height / width - TALLEST).max(0.0)).floor();
        let breaks: usize = self.contents.iter().map(Content::breaks).sum();
        let area = (width * height).round();
        [
            (overflow + imbalance) as i64,
            i64::from(self.is_ambiguous),
            i64::from(self.flow != natural),
            self.fit as i64,
            breaks as i64,
            area as i64,
        ]
    }
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> String {
    let tree = Tree::new(&diagram.nodes);
    let flows = diagram.flow.map_or(vec![Flow::Downward, Flow::Rightward], |flow| vec![flow]);
    let forms = flows.iter().flat_map(|&flow| [Fit::Usual, Fit::Tight, Fit::Narrow].map(|fit| (flow, fit)));
    let measured: Vec<_> = forms.map(|(flow, fit)| (flow, fit, content::measure(&tree, flow, fit, fonts))).collect();
    let natural = if tree.levels() <= LEVELS_DOWN { Flow::Downward } else { Flow::Rightward };
    let layouts = measured.iter().flat_map(|(flow, fit, contents)| {
        let (down, right) = match flow {
            Flow::Downward => (Some(down::arrange(&tree, contents, *fit)), None),
            Flow::Rightward => (None, Some(right::arrange(&tree, contents, *fit))),
        };
        down.into_iter().flatten().chain(right)
    });
    let layout = layouts.min_by_key(|layout| layout.flaws(natural)).expect("there is a layout for each direction");

    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, layout.size.width);
    let left = ((width - layout.size.width) / 2.0).round();
    draw_links(&mut canvas, diagram, &tree, &layout, (left, top));
    for (id, (content, place)) in layout.contents.iter().zip(&layout.places).enumerate() {
        let place = Place { area: place.area.translate(left, top), ..*place };
        content.draw(&mut canvas, &place, diagram.delta, tree.depths[id]);
    }
    canvas.finish(diagram, Size { width, height: ceil8(top + layout.size.height + MARGIN) })
}

/// Draws the links in one path for each element that holds others, or one for each change.
fn draw_links(canvas: &mut Canvas, diagram: &Diagram, tree: &Tree, layout: &Layout, (left, top): (f64, f64)) {
    let theme = canvas.theme;
    // A link is added with one of its ends, and removed with the one it leads to.
    let change = |id: &NodeId| {
        let node = &tree.nodes[*id];
        let is_held_by_new = node.holder.is_some_and(|holder| tree.nodes[holder].change == Some(Change::Added));
        if is_held_by_new { Some(Change::Added) } else { node.change.filter(|change| *change != Change::Changed) }
    };
    for pieces in layout.pieces.chunk_by(|a, b| a.from == b.from) {
        for wanted in [None, Some(Change::Removed), Some(Change::Added)] {
            let is_wanted = |piece: &&Piece| {
                let first = change(&piece.to[0]);
                let shared = first.filter(|_| piece.to.iter().all(|id| change(id) == first));
                shared == wanted
            };
            let data: String = pieces.iter().filter(is_wanted).map(|piece| piece.path(left, top)).collect();
            if data.is_empty() {
                continue;
            }
            let (color, line) = match wanted {
                _ if !diagram.delta => (theme.link.as_str(), LINK_WIDTH),
                Some(change) => (delta::color(change, theme), LINK_WIDTH),
                None => (theme.unchanged.as_str(), delta::QUIET_LINK),
            };
            canvas.path(&data, "none", Some((color, line)));
        }
    }
}

impl Piece {
    fn path(&self, left: f64, top: f64) -> String {
        let points: Vec<_> = self.points.iter().map(|point| Point::new(point.x + left, point.y + top)).collect();
        Link::plain(&points, self.radius, self.straight).data
    }
}
