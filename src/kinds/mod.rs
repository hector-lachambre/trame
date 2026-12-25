//! The kinds of diagrams, one module for each.
//!
//! A kind is its language ([`Grammar`]) and what the engine can do for it ([`Traits`]). The rest of the compiler reads both,
//! and never asks which kind it draws. To add one: a module with its `KIND`, a line in [`ALL`], a page
//! in `docs/kinds/` and its row in the README.

mod architecture;
mod aws;
mod classes;
mod entities;
mod flowchart;
pub mod git_graph;
mod layers;
mod mindmap;
mod nesting;
pub mod quadrant;
mod sankey;
mod sequence;
mod states;
mod swimlane;
pub mod timeline;
mod tree;

use crate::diagnostic::{Diagnostic, Result};
use crate::grammar::Grammar;
use crate::graph::Traits;
use crate::model::Diagram;
use crate::text::Fonts;
use crate::theme::Theme;

pub static ALL: [&Kind; 15] = [
    &architecture::KIND,
    &flowchart::KIND,
    &aws::KIND,
    &sequence::KIND,
    &entities::KIND,
    &classes::KIND,
    &timeline::KIND,
    &git_graph::KIND,
    &states::KIND,
    &swimlane::KIND,
    &layers::KIND,
    &sankey::KIND,
    &tree::KIND,
    &mindmap::KIND,
    &quadrant::KIND,
];

/// Draws a whole diagram.
pub type Render = fn(&Diagram, &Theme, &Fonts) -> Result<String>;

/// What a diagram is about. Each kind has its vocabulary, its look and its idea of a good composition.
#[derive(Debug)]
pub struct Kind {
    pub name: &'static str,
    pub grammar: Grammar,
    pub traits: Traits,
    /// For a kind that leaves nothing to compose.
    pub render: Option<Render>,
    /// What compiles, but may confuse the reader.
    pub warnings: fn(&Diagram) -> Vec<Diagnostic>,
}

impl Kind {
    /// Elements in groups and links between them, composed by the engine.
    const GRAPH: Kind = Kind {
        name: "",
        grammar: Grammar::GRAPH,
        traits: Traits::STANDARD,
        render: None,
        warnings: unexplained_dashes,
    };

    pub fn named(name: &str) -> Option<&'static Kind> {
        ALL.into_iter().find(|kind| kind.name == name)
    }
}

fn unexplained_dashes(diagram: &Diagram) -> Vec<Diagnostic> {
    let dashed = diagram.edges().find(|edge| edge.dashed && diagram.legend.dashed.is_none());
    let warning = dashed.map(|edge| {
        Diagnostic::at(edge.span, "nothing tells the reader what a dashed link means")
            .warning()
            .help("add `[legend-dashed: \"Asynchronous\"]` to the first line, or use `->`")
    });
    warning.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::ALL;

    fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else {
                found.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    /// What a kind needs goes in its grammar or in its traits, where the next kind can use it too.
    #[test]
    fn nothing_but_the_kinds_knows_their_names() {
        let mut files = Vec::new();
        sources(Path::new("src"), &mut files);
        files.retain(|(path, _)| !path.starts_with("src/kinds"));
        assert!(files.len() > 20);
        let modules = ALL.map(|kind| format!("kinds::{}", kind.name.replace('-', "_")));
        for (path, content) in files {
            let code = content.split("#[cfg(test)]").next().unwrap();
            assert!(!code.contains("kind.name =="), "{path} compares the name of a kind");
            // The content of a diagram is described in the model, and each kind has its own.
            let is_free = path.ends_with("model.rs");
            let named = modules.iter().find(|module| code.contains(*module));
            assert!(is_free || named.is_none(), "{path} uses {}", named.unwrap());
        }
    }
}
