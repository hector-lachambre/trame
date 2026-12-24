//! `trame`, a deterministic diagram compiler.
//!
//! The source says what the diagram holds and, when it matters, how it is composed. The compiler
//! owns everything that is measured: sizes, spacing, routes, labels. The same source always gives the
//! same bytes. A composition can be kept in a lock, so that it outlives a change of wording.

mod delta;
pub mod diagnostic;
mod diff;
pub mod editor;
mod geometry;
mod grammar;
mod graph;
mod icons;
mod kinds;
mod label;
mod lock;
mod loops;
mod model;
mod numbers;
mod parser;
mod phases;
mod png;
mod pool;
mod shapes;
mod source;
mod svg;
mod table;
mod text;
mod theme;

use std::path::Path;

pub use diagnostic::{Diagnostic, Result};
pub use diff::{Difference, Version, diff};
pub use png::to_png;

use geometry::Size;
use graph::{Drawing, FRAME_ICON, Needs};
use model::{Diagram, Edge};
use shapes::Content;
use text::{Fonts, GROUP_TITLE, LABEL};
use theme::Theme;

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Overrides the theme named in the source.
    pub theme: Option<String>,
    /// The lock written by a previous compilation. Ignored once the structure has changed.
    pub lock: Option<String>,
}

/// A finished drawing, and what its author should know about it.
#[derive(Debug, Clone)]
pub struct Compiled {
    pub svg: String,
    pub warnings: Vec<Diagnostic>,
    /// The composition to keep for the next time, when the compiler had to look for one.
    pub lock: Option<String>,
}

/// Compiles a source to a standalone SVG. Theme files are looked up from `base`.
pub fn compile(source: &str, base: &Path, options: &Options) -> Result<Compiled> {
    let (diagram, theme, fonts) = read(source, base, options.theme.as_deref())?;
    let (svg, lock) = match diagram.kind.render {
        Some(render) => (render(&diagram, &theme, &fonts), None),
        None => {
            let Composition { contents, drawing, lock } = compose(source, &diagram, &fonts, options)?;
            (graph::render(&diagram, &drawing, &contents, &theme, &fonts), lock)
        }
    };
    Ok(Compiled { svg, warnings: warnings(&diagram), lock })
}

/// What can be said about a source without composing it, which takes no time: everything but what a `grid` makes impossible.
pub fn check(source: &str, base: &Path) -> Vec<Diagnostic> {
    read(source, base, None).map_or_else(|error| vec![error], |(diagram, ..)| warnings(&diagram))
}

fn read(source: &str, base: &Path, theme: Option<&str>) -> Result<(Diagram, Theme, Fonts)> {
    let diagram = parser::parse(source)?;
    let fonts = Fonts::new();
    check_glyphs(&diagram, &fonts)?;
    let theme = Theme::load(theme.or(diagram.theme.as_deref()).unwrap_or("light"), base)?;
    Ok((diagram, theme, fonts))
}

fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    [(diagram.kind.warnings)(diagram), delta::warnings(diagram)].concat()
}

/// Icon names: the built-in ones, or those of the AWS set that hold `search`.
pub fn icon_names(aws: bool, search: &str) -> Vec<String> {
    if aws {
        icons::aws_matches(search).into_iter().map(|name| format!("aws/{name}")).collect()
    } else {
        icons::line_names().filter(|name| name.contains(search)).map(str::to_owned).collect()
    }
}

/// The composition the compiler chose, written as a `grid` block ready to paste in the source.
pub fn grid(source: &str, options: &Options) -> Result<String> {
    let diagram = parser::parse(source)?;
    if !diagram.kind.grammar.has_grid() {
        return Err(Diagnostic::new(format!("`{}` has no grid", diagram.kind.name))
            .help("the order of the source decides where everything goes"));
    }
    let composition = compose(source, &diagram, &Fonts::new(), options)?;
    Ok(write_grid(&diagram, &composition.drawing))
}

struct Composition {
    contents: Vec<Content>,
    drawing: Drawing,
    lock: Option<String>,
}

/// Draws the composition of the source or of the lock, or looks for one.
fn compose(source: &str, diagram: &Diagram, fonts: &Fonts, options: &Options) -> Result<Composition> {
    let is_free = diagram.grid.is_none();
    if let Some(grid) = options.lock.as_deref().filter(|_| is_free).and_then(|lock| lock::read(lock, diagram)) {
        // A damaged lock, or texts that no longer fit, are no reason to fail: look for a composition again.
        let kept = parser::parse(&format!("{source}\n{grid}")).and_then(|diagram| lay_out(&diagram, fonts));
        if let Ok((contents, drawing)) = kept {
            return Ok(Composition { contents, drawing, lock: None });
        }
    }
    let (contents, drawing) = lay_out(diagram, fonts)?;
    let lock = is_free.then(|| lock::write(diagram, &write_grid(diagram, &drawing)));
    Ok(Composition { contents, drawing, lock })
}

fn lay_out(diagram: &Diagram, fonts: &Fonts) -> Result<(Vec<Content>, Drawing)> {
    // From 10 to 22 elements, boxes and gaps shrink so that the texts stay readable on a page.
    let traits = &diagram.kind.traits;
    let is_delta = diagram.delta;
    let tightness = diagram.crowding();
    let text_limit = shapes::text_limit(diagram);
    let mut contents: Vec<Content> =
        diagram.nodes.iter().map(|node| shapes::measure(node, tightness, text_limit, fonts)).collect();
    shapes::match_decisions(diagram, &mut contents);
    table::settle(diagram, &mut contents, fonts);
    delta::settle(diagram, &mut contents);
    let lane_titles: Vec<Size> =
        diagram.groups.iter().filter(|_| traits.lanes).map(|lane| pool::measure_title(lane, fonts)).collect();
    let label_size = |edge: &Edge, lines: &[String]| {
        let mark = if edge.relation.is_some() && !lines.is_empty() { table::READING_MARK } else { 0.0 };
        let size = label::size(edge, lines, if is_delta { text::label(tightness) } else { LABEL }, fonts)?;
        // The signs of a delta are taller than a line.
        let least = if is_delta { 2.0 * delta::LABEL_SIGN } else { 0.0 };
        Some(Size { width: size.width + mark, height: size.height.max(least) })
    };
    let measure = |edge: &Edge| {
        let lines = edge.label.as_ref().map(|label| text::label_lines(label, traits.label_limit, fonts));
        label_size(edge, &lines.unwrap_or_default())
    };
    let needs = Needs {
        nodes: contents.iter().map(|content| content.size).collect(),
        own_size: diagram.nodes.iter().map(shapes::keeps_own_size).collect(),
        labels: diagram.edges().map(measure).collect(),
        narrow_labels: diagram
            .edges()
            .map(|edge| label_size(edge, &text::narrow_label(edge.label.as_ref()?, traits.label_limit, fonts)?))
            .collect(),
        loops: loops::loops(diagram, measure),
        conditions: diagram.edges().map(|edge| shapes::is_decision(diagram, edge.from)).collect(),
        lane_header: if traits.lanes { pool::measure_header(&lane_titles) } else { Size::default() },
        group_titles: if traits.lanes {
            lane_titles
        } else {
            diagram
                .groups
                .iter()
                .map(|group| match group.frame {
                    // The title starts after an icon in the corner.
                    Some(_) => Size {
                        width: fonts.width(&group.title, GROUP_TITLE)
                            + delta::title_offset(group.change)
                            + FRAME_ICON
                            + 12.0,
                        height: FRAME_ICON,
                    },
                    None => Size {
                        width: fonts.width(&group.title, GROUP_TITLE) + delta::title_offset(group.change),
                        height: GROUP_TITLE.line_height,
                    },
                })
                .collect()
        },
        phase_titles: diagram.phases.iter().map(|phase| phases::measure(phase, fonts)).collect(),
        group_heights: (0..diagram.groups.len()).map(|group| diagram.group_height(group)).collect(),
        families: graph::Families::new(diagram),
        foreign_groups: graph::foreign_groups(diagram),
        alike_groups: if traits.weights.alike_groups { graph::alike_groups(diagram) } else { Vec::new() },
        frames: traits.frames,
        spacing: 1.0 - 0.35 * tightness,
        between_labels: traits.between_labels,
        outer_labels: traits.outer_labels,
        symbol: traits.symbol,
        shortest_link: if is_delta { delta::SHORTEST_LINK } else { 0.0 },
        // A sign or a number stands on a corner of the elements.
        corner: if is_delta || diagram.nodes.iter().any(|node| node.number.is_some()) { delta::CORNER } else { 28.0 },
    };
    let drawing = graph::draw(diagram, &needs)?;
    Ok((contents, drawing))
}

fn write_grid(diagram: &Diagram, drawing: &Drawing) -> String {
    let columns = drawing.cells.iter().map(|c| c.right).max().unwrap_or(0) + 1;
    let rows = drawing.cells.iter().map(|c| c.bottom).max().unwrap_or(0) + 1;
    let name_at = |x: usize, y: usize| {
        let node =
            drawing.cells.iter().position(|c| (c.left..=c.right).contains(&x) && (c.top..=c.bottom).contains(&y));
        node.map_or(".", |node| diagram.nodes[node].name.as_str())
    };
    let widths: Vec<usize> =
        (0..columns).map(|x| (0..rows).map(|y| name_at(x, y).chars().count()).max().unwrap_or(1)).collect();
    let mut out = String::from("grid {\n");
    for y in 0..rows {
        let row: Vec<String> =
            widths.iter().enumerate().map(|(x, &width)| format!("{:width$}", name_at(x, y))).collect();
        out.push_str(&format!("  {}\n", row.join("  ").trim_end()));
    }
    out.push_str("}\n");
    out
}

fn check_glyphs(diagram: &Diagram, fonts: &Fonts) -> Result<()> {
    let at = |span: diagnostic::Span| move |error: Diagnostic| Diagnostic { span: Some(span), ..error };
    fonts.check(&diagram.title)?;
    diagram.subtitle.as_deref().map_or(Ok(()), |text| fonts.check(text))?;
    for node in &diagram.nodes {
        fonts.check(&node.title).map_err(at(node.span))?;
        node.description.as_deref().map_or(Ok(()), |text| fonts.check(text)).map_err(at(node.span))?;
        for text in node.fields.iter().flat_map(|field| [Some(&field.name), field.kind.as_ref()]).flatten() {
            fonts.check(text).map_err(at(node.span))?;
        }
    }
    for group in &diagram.groups {
        fonts.check(&group.title).map_err(at(group.span))?;
    }
    for phase in &diagram.phases {
        fonts.check(&phase.title).map_err(at(phase.span))?;
    }
    for section in &diagram.sections {
        section.title.as_deref().map_or(Ok(()), |title| fonts.check(title)).map_err(at(section.span))?;
    }
    for edge in diagram.edges() {
        edge.label.as_deref().map_or(Ok(()), |text| fonts.check(text)).map_err(at(edge.span))?;
    }
    for step in &diagram.steps {
        if let model::Step::Section(text) | model::Step::Open(_, text) | model::Step::Else(text) = step {
            fonts.check(text)?;
        }
    }
    for (text, span) in diagram.history.texts() {
        fonts.check(text).map_err(at(span))?;
    }
    for edge in diagram.own_links() {
        edge.label.as_deref().map_or(Ok(()), |text| fonts.check(text)).map_err(at(edge.span))?;
    }
    for text in [&diagram.legend.highlight, &diagram.legend.dashed].into_iter().flatten() {
        fonts.check(text)?;
    }
    Ok(())
}
