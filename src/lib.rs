//! `trame`, a deterministic diagram compiler.
//!
//! The source says what the diagram holds and, when it matters, how it is composed. The compiler
//! owns everything that is measured: sizes, spacing, routes, labels. The same source always gives the
//! same bytes. A composition can be kept in a lock, so that it outlives a change of wording.

mod architecture_delta;
mod aws;
pub mod diagnostic;
mod entity;
mod geometry;
mod git_graph;
mod graph;
mod icons;
mod lock;
mod model;
mod parser;
mod png;
mod sequence;
mod shapes;
mod states;
mod svg;
mod swimlane;
mod text;
mod theme;
mod timeline;

use std::path::Path;

pub use diagnostic::{Diagnostic, Result};
pub use png::to_png;

use geometry::Size;
use graph::{Drawing, FRAME_ICON, Frames, Needs};
use model::{Diagram, DiagramKind};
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
    let diagram = parser::parse(source)?;
    let fonts = Fonts::new();
    check_glyphs(&diagram, &fonts)?;
    let name = options.theme.as_deref().or(diagram.theme.as_deref()).unwrap_or("light");
    let theme = Theme::load(name, base)?;
    let (svg, lock) = match diagram.kind {
        DiagramKind::Sequence => (sequence::render(&diagram, &theme, &fonts), None),
        DiagramKind::Timeline => (timeline::render(&diagram, &theme, &fonts), None),
        DiagramKind::GitGraph => (git_graph::render(&diagram, &theme, &fonts), None),
        _ => {
            let Composition { contents, drawing, lock } = compose(source, &diagram, &fonts, options)?;
            (graph::render(&diagram, &drawing, &contents, &theme, &fonts), lock)
        }
    };
    Ok(Compiled { svg, warnings: warnings(&diagram), lock })
}

/// Icon names: the built-in ones, or those of the AWS set that hold `search`.
pub fn icon_names(aws: bool, search: &str) -> Vec<String> {
    if aws {
        icons::aws_matches(search).into_iter().map(|name| format!("aws/{name}")).collect()
    } else {
        icons::line_names().filter(|name| name.contains(search)).map(str::to_owned).collect()
    }
}

/// What compiles, but may confuse the reader of the diagram.
fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    // In a sequence, a dashed message is a reply: this is the usual notation.
    let unexplained = diagram.kind != DiagramKind::Sequence && diagram.legend.dashed.is_none();
    let dashed = diagram.edges().find(|edge| edge.dashed && unexplained);
    let warning = |edge: &model::Edge| {
        Diagnostic::at(edge.span, "nothing tells the reader what a dashed link means")
            .warning()
            .help("add `legend dashed \"Asynchronous\"`, or use `->`")
    };
    let astray = |edge: &model::Edge| {
        Diagnostic::at(edge.span, "this reply answers no call")
            .warning()
            .help("write `->>` for a message that waits for no answer, or `->` for a call")
    };
    let replies = sequence::astray_replies(diagram).into_iter().map(astray);
    dashed.map(warning).into_iter().chain(replies).chain(architecture_delta::warnings(diagram)).collect()
}

/// The composition the compiler chose, written as a `grid` block ready to paste in the source.
pub fn grid(source: &str, options: &Options) -> Result<String> {
    let diagram = parser::parse(source)?;
    if diagram.kind == DiagramKind::Sequence {
        return Err(Diagnostic::new("a sequence diagram has no grid"));
    }
    if diagram.kind == DiagramKind::Timeline {
        return Err(Diagnostic::new("a timeline has no grid").help("the dates decide where everything goes"));
    }
    if diagram.kind == DiagramKind::GitGraph {
        return Err(Diagnostic::new("a git graph has no grid"));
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
    let is_aws = diagram.kind == DiagramKind::Aws;
    let is_delta = diagram.kind == DiagramKind::ArchitectureDelta;
    let is_swimlane = diagram.kind == DiagramKind::Swimlane;
    let tightness = diagram.crowding();
    let text_limit = shapes::text_limit(diagram);
    let mut contents: Vec<Content> =
        diagram.nodes.iter().map(|node| shapes::measure(node, tightness, text_limit, fonts)).collect();
    shapes::match_decisions(diagram, &mut contents);
    entity::settle(diagram, &mut contents, fonts);
    architecture_delta::settle(diagram, &mut contents);
    let lane_titles: Vec<Size> =
        diagram.groups.iter().filter(|_| is_swimlane).map(|lane| swimlane::measure_title(lane, fonts)).collect();
    let needs = Needs {
        nodes: contents.iter().map(|content| content.size).collect(),
        own_size: diagram.nodes.iter().map(shapes::keeps_own_size).collect(),
        labels: diagram
            .edges()
            .map(|edge| {
                if is_delta {
                    return architecture_delta::label_size(edge, text::label(tightness), fonts);
                }
                let mark = if edge.relation.is_some() { entity::READING_MARK } else { 0.0 };
                let lines = states::label_lines(diagram.kind, edge.label.as_ref()?, fonts);
                Some(Size { width: fonts.widest(&lines, LABEL) + mark, height: text::label_height(lines.len()) })
            })
            .collect(),
        narrow_labels: diagram
            .edges()
            .map(|edge| {
                let lines = states::narrow_label(diagram.kind, edge.label.as_ref()?, fonts)?;
                Some(Size { width: fonts.widest(&lines, LABEL), height: text::label_height(lines.len()) })
            })
            .collect(),
        loops: states::loops(diagram, fonts),
        conditions: diagram.edges().map(|edge| shapes::is_decision(diagram, edge.from)).collect(),
        lane_header: if is_swimlane { swimlane::measure_header(&lane_titles) } else { Size::default() },
        group_titles: if is_swimlane {
            lane_titles
        } else {
            diagram
                .groups
                .iter()
                .map(|group| Size {
                    width: fonts.width(&group.title, GROUP_TITLE)
                        + if is_aws { FRAME_ICON + 12.0 } else { architecture_delta::title_offset(group.change) },
                    height: if is_aws { FRAME_ICON } else { GROUP_TITLE.line_height },
                })
                .collect()
        },
        group_heights: (0..diagram.groups.len()).map(|group| diagram.group_height(group)).collect(),
        families: graph::Families::new(diagram),
        foreign_groups: graph::foreign_groups(diagram),
        alike_groups: if is_aws { graph::alike_groups(diagram) } else { Vec::new() },
        frames: match diagram.kind {
            DiagramKind::Aws => Frames::TIGHT,
            DiagramKind::Swimlane => Frames::LANES,
            _ => Frames::ROOMY,
        },
        spacing: 1.0 - 0.35 * tightness,
        between_labels: if diagram.kind == DiagramKind::States {
            states::BETWEEN_LABELS
        } else {
            graph::LABEL_CLEARANCE
        },
        outer_labels: diagram.kind == DiagramKind::States,
        symbol: if diagram.kind == DiagramKind::Entities { entity::SYMBOL } else { 0.0 },
        shortest_link: if is_delta { architecture_delta::SHORTEST_LINK } else { 0.0 },
        corner: if is_delta { architecture_delta::CORNER } else { 28.0 },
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
    for edge in diagram.nodes.iter().flat_map(|node| &node.loops) {
        edge.label.as_deref().map_or(Ok(()), |text| fonts.check(text)).map_err(at(edge.span))?;
    }
    for text in [&diagram.legend.highlight, &diagram.legend.dashed].into_iter().flatten() {
        fonts.check(text)?;
    }
    Ok(())
}
