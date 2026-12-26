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
pub mod gantt;
pub mod git_graph;
mod layers;
mod mindmap;
mod nesting;
pub mod quadrant;
mod sankey;
mod sequence;
mod states;
mod swimlane;
mod timeline;
mod tree;

use crate::diagnostic::{Diagnostic, Result, closest};
use crate::grammar::Grammar;
use crate::graph::Traits;
use crate::model::Diagram;
use crate::text::Fonts;
use crate::theme::Theme;

pub static ALL: [&Kind; 16] = [
    &architecture::KIND,
    &flowchart::KIND,
    &aws::KIND,
    &sequence::KIND,
    &entities::KIND,
    &classes::KIND,
    &timeline::KIND,
    &gantt::KIND,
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
    /// What it shows, as in the README.
    pub help: &'static str,
    /// Its documentation, with a source to copy.
    pub page: &'static str,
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
        help: "",
        page: "",
        grammar: Grammar::GRAPH,
        traits: Traits::STANDARD,
        render: None,
        warnings: unexplained_dashes,
    };

    pub fn named(name: &str) -> Option<&'static Kind> {
        ALL.into_iter().find(|kind| kind.name == name)
    }

    /// The kind that the author asks for, or what to write instead.
    pub fn find(word: &str) -> Result<&'static Kind> {
        Kind::named(word).ok_or_else(|| {
            Diagnostic::new(format!("`{word}` is not a kind of diagram")).help(match Kind::close_to(word) {
                Some(kind) => format!("did you mean `{}`?", kind.name),
                None => format!("the first word of a source is its kind. The kinds are {}", Kind::names()),
            })
        })
    }

    pub fn names() -> String {
        ALL.map(|kind| format!("`{}`", kind.name)).join(", ")
    }

    /// The source to copy of its page.
    pub fn starter(&self) -> &'static str {
        let mut blocks = self.page.split("```").skip(1).step_by(2).map(str::trim);
        let start = format!("{} \"", self.name);
        blocks.find(|block| block.starts_with(&start)).expect("every page has a source to copy")
    }

    /// The kind that the author may have meant: another name for it, or the same one with a typing mistake.
    pub fn close_to(word: &str) -> Option<&'static Kind> {
        let known = word.to_lowercase().replace('-', "");
        let has_alias = |kind: &&Kind| kind.grammar.aliases.contains(&known.as_str());
        ALL.into_iter()
            .find(has_alias)
            .or_else(|| closest(word, ALL.iter().map(|kind| kind.name)).and_then(Kind::named))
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

    /// Another name leads to one kind only, and is written as `Kind::close_to` reads it.
    #[test]
    fn the_other_names_are_not_ambiguous() {
        let mut known: Vec<String> = ALL.iter().map(|kind| kind.name.replace('-', "")).collect();
        for alias in ALL.iter().flat_map(|kind| kind.grammar.aliases) {
            assert_eq!(alias.to_lowercase().replace('-', ""), *alias);
            assert!(!known.iter().any(|name| name == alias), "{alias} is there twice");
            known.push((*alias).to_owned());
        }
    }

    /// An editor shows these texts, and the README has those of the kinds.
    #[test]
    fn everything_is_explained() {
        let readme = std::fs::read_to_string("README.md").unwrap();
        for kind in ALL {
            assert!(readme.contains(&format!("| {} |", kind.help)), "{}: {}", kind.name, kind.help);
            let grammar = &kind.grammar;
            let of_links = grammar.link.map_or(&[][..], |(_, options)| options);
            let options = grammar.keywords().flat_map(|keyword| keyword.options);
            let options = options.chain(grammar.options).chain(grammar.fields).chain(of_links);
            let texts = options.map(|choice| (choice.name, choice.help));
            for (word, help) in texts.chain(grammar.keywords().map(|keyword| (keyword.word, keyword.help))) {
                assert!(!help.is_empty() && !help.ends_with('.'), "{} {word}: `{help}`", kind.name);
            }
            for keyword in grammar.keywords() {
                assert!(keyword.usage().starts_with(&format!("{} ", keyword.word)), "{} {}", kind.name, keyword.word);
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
