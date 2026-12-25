//! Final inspection. Nothing leaves the compiler with one of these defects.
//!
//! The stages before are built to avoid them, so a defect found here is either a composition that
//! cannot work or a bug, never something for the reader to discover.

use super::{Drawing, Path, outline};
use crate::geometry::Rect;
use crate::model::{Diagram, Edge, Endpoint, Role};
use crate::shapes::{self, ICON};
use crate::table;

/// Lists the defects of a drawing, in plain words.
pub fn audit(diagram: &Diagram, drawing: &Drawing) -> Vec<String> {
    let mut defects = Vec::new();
    let edges: Vec<&Edge> = diagram.edges().collect();
    let name = |node: usize| &diagram.nodes[node].name;
    let link_name = |link: usize| {
        let end = |endpoint| match endpoint {
            Endpoint::Node(node) => &diagram.nodes[node].name,
            Endpoint::Group(group) => &diagram.groups[group].name,
        };
        format!("{} -> {}", end(edges[link].from), end(edges[link].to))
    };

    for (a, rect) in drawing.nodes.iter().enumerate() {
        for (b, other) in drawing.nodes.iter().enumerate().skip(a + 1) {
            if rect.overlaps(*other) {
                defects.push(format!("`{}` and `{}` overlap", name(a), name(b)));
            }
        }
    }
    for (link, path) in drawing.links.iter().enumerate() {
        for (node, rect) in drawing.nodes.iter().enumerate() {
            let is_end = [edges[link].from, edges[link].to].contains(&Endpoint::Node(node));
            // Links touch the elements they join, never the others.
            let area = match (is_end, diagram.nodes[node].role) {
                (false, _) => shapes::visible(&diagram.nodes[node], *rect).inflate(4.0),
                // Links reach further inside the box of a diamond, or of an element without an outline.
                (true, Role::Icon) => Rect::centered(rect.center(), ICON, ICON),
                (true, Role::Entity) => core(rect.inflate(-table::halo(&diagram.nodes[node])), 0.7),
                (true, Role::Decision | Role::Person | Role::External) => core(*rect, 0.5),
                (true, _) => core(*rect, 0.7),
            };
            if area.hit_by_line(path.points()) {
                defects.push(format!("the link `{}` runs over `{}`", link_name(link), name(node)));
            }
        }
        for (group, title) in drawing.titles.iter().enumerate() {
            if title.inflate(2.0).hit_by_line(path.points()) {
                let group = &diagram.groups[group].name;
                defects.push(format!("the link `{}` runs over the title of `{group}`", link_name(link)));
            }
        }
    }
    for (link, label) in drawing.labels.iter().enumerate() {
        let Some(label) = label else { continue };
        if touches_anything(link, *label, drawing, edges[link].has_bare_sign()) {
            defects.push(format!("the label of `{}` touches something", link_name(link)));
        }
    }
    for own in &drawing.loops {
        let near = own.areas().map(|area| area.inflate(3.0));
        let rects = drawing.titles.iter().chain(drawing.labels.iter().flatten());
        let lines = drawing.links.iter().map(Path::drawn).chain(drawing.groups.iter().map(|g| outline(*g).to_vec()));
        if rects.copied().any(|rect| near.iter().any(|area| area.overlaps(rect)))
            || drawing.nodes.iter().any(|node| near[1].overlaps(*node))
            || lines.into_iter().any(|line| near.iter().any(|area| area.hit_by_line(&line)))
        {
            defects.push("a transition of a state to itself touches something".to_owned());
        }
    }
    defects
}

/// The middle of an element, where its text is.
fn core(rect: Rect, share: f64) -> Rect {
    Rect::centered(rect.center(), rect.width * share, rect.height * share)
}

fn touches_anything(link: usize, label: Rect, drawing: &Drawing, is_on_its_link: bool) -> bool {
    let near = label.inflate(3.0);
    let others = drawing.labels.iter().enumerate().filter(|(other, _)| *other != link).filter_map(|(_, label)| *label);
    let mut links = drawing.links.iter().enumerate().filter(|(other, _)| !(is_on_its_link && *other == link));
    drawing.nodes.iter().chain(&drawing.titles).copied().chain(others).any(|rect| near.overlaps(rect))
        || links.any(|(_, path)| near.hit_by_line(&path.drawn()))
        || drawing.groups.iter().any(|frame| near.hit_by_line(&outline(*frame)))
}
