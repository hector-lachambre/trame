//! Two versions of a diagram: what is refused, what the drawing guarantees, and random sources.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::Random;
use trame::{Compiled, Diagnostic, Options, compile};

fn compiled(source: &str) -> Compiled {
    compile(source, Path::new("."), &Options::default())
        .unwrap_or_else(|error| panic!("{}\n{source}", error.render("test.trame", source)))
}

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

fn assert_error(source: &str, (line, column): (usize, usize), message: &str, help: &str) {
    let error = error(source);
    assert_eq!(error.span.map(|span| (span.line, span.column)), Some((line, column)), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

/// Three elements on lines 2 to 4, one for each fate.
const START: &str = "architecture \"T\" [delta]\nservice kept\nservice new [added]\nservice old [removed]\n";

#[test]
fn a_link_lives_as_long_as_its_ends() {
    let link = |line: &str| format!("{START}{line}");
    assert_error(&link("kept -> new"), (5, 1), "`new` is added, and this link is not", "`[added]`");
    assert_error(&link("kept -> new [changed]"), (5, 1), "`new` is added", "`[added]`");
    assert_error(&link("old -> kept \"x\""), (5, 1), "`old` is removed, and this link is not", "`[removed]`");
    assert_error(&link("new -> old [added]"), (5, 1), "`new` is added and `old` is removed", "never exist");
    assert_error(&link("kept -> new, old [added]"), (5, 1), "`old` is removed", "`[removed]`");
    compiled(&link("kept -> new [added]\nold -> kept [removed]"));
    let group = "architecture \"T\" [delta]\nservice a\ngroup g [added] {\nservice b [added]\n}\na -> g";
    assert_error(group, (6, 1), "`g` is added", "`[added]`");
}

#[test]
fn a_group_takes_its_elements_away() {
    let group = |change: &str, element: &str| {
        format!("architecture \"T\" [delta]\ngroup g {change} {{\nservice a {element}\n}}\nservice b [changed]")
    };
    assert_error(&group("[removed]", ""), (3, 9), "`a` stays in `g`, which is removed", "`[removed]`");
    assert_error(&group("[removed]", "[added]"), (3, 9), "`a` stays in `g`", "new version");
    assert_error(&group("[added]", "[removed]"), (3, 9), "`a` is removed from `g`", "old version");
    compiled(&group("[removed]", "[removed]"));
    // A new frame can gather elements that were already there.
    compiled(&group("[added]", ""));
    compiled(&group("[changed]", "[removed]"));
    let nested = "architecture \"T\" [delta]\ngroup g [removed] {\ngroup h {\nservice a [removed]\n}\n}";
    assert_error(nested, (3, 7), "`h` stays in `g`", "`[removed]`");
}

#[test]
fn a_change_is_an_option() {
    let line = |line: &str| format!("architecture \"T\" [delta]\nservice a\nservice b\n{line}");
    assert_error(&line("service c [added, removed]"), (4, 19), "already `added`", "keep one");
    assert_error(&line("service c added"), (4, 11), "nothing is expected here", "between brackets");
    assert_error(&line("service c [remove]"), (4, 12), "`remove` is not an option of `service`", "`removed`");
    assert_error(&line("a -> b \"REST\" [addded]"), (4, 16), "`addded` is not an option of a link", "`added`");
    assert_error(&line("a -> b [new]"), (4, 9), "not an option of a link", "did you mean `added`?");
    assert_error(&line("a -> b [bold]"), (4, 9), "not an option of a link", "`added`, `removed`, `changed`");
    assert_error(&line("group g [added: yes] {\nservice c\n}"), (4, 17), "`added` has no value", "`[added]`");
}

#[test]
fn a_change_only_exists_between_two_versions() {
    let help = "`architecture \"…\" [delta]`";
    assert_error("architecture \"T\"\nservice a [added]", (2, 12), "between two versions", help);
    assert_error("architecture \"T\"\nservice a\nservice b\na -> b [removed]", (4, 9), "between two versions", help);
    assert_error("timeline \"T\"\nevent 1998 \"a\"\nevent 2004 \"b\" [changed]", (3, 17), "not an option", "");
    // These words are names like any other.
    compiled("architecture \"T\" [delta]\nservice added\nservice b [changed, description: \"v2\"]\nadded -> b");
}

#[test]
fn a_diagram_without_any_change_is_refused() {
    let source = "\narchitecture \"T\" [delta]\nservice a\nservice b\na -> b";
    assert_error(source, (2, 1), "nothing changes", "remove `delta`");
    compiled(&format!("{source} [added]"));
}

#[test]
fn a_link_is_written_once() {
    let start = "architecture \"T\" [delta]\nservice a\nservice b\na -> b \"REST\"\n";
    assert_error(&format!("{start}a -> b \"REST\" [added]"), (5, 1), "line 4 already draws this link", "once");
    let replaced = format!("{} [removed]\na -> b \"gRPC\" [added]", start.trim_end());
    assert!(compiled(&replaced).svg.contains(">gRPC<"));
}

#[test]
fn a_change_without_a_word_is_a_warning() {
    let warnings = |source: &str| compiled(source).warnings;
    let vague = "architecture \"T\" [delta]\nstore a [changed]\nservice b\nb -> a [changed]";
    let found = warnings(vague);
    assert_eq!(found.iter().map(|warning| warning.span.unwrap().line).collect::<Vec<_>>(), [2, 4]);
    assert!(found[0].render("t.trame", vague).starts_with("warning: nothing tells the reader what changes"));
    let clear = "architecture \"T\" [delta]\nstore a [changed, description: \"14 to 17\"]\nservice b\nb -> a \"HTTP to gRPC\" [changed]";
    assert!(warnings(clear).is_empty());
}

#[test]
fn every_kind_of_graph_shows_two_versions() {
    for (kind, body) in [
        ("flowchart", "step a\ndecision b [added]\na -> b [added]"),
        ("swimlane", "lane l {\nstep a\n}\nlane m [added] {\nstep b [added]\n}\na -> b [added]"),
        ("states", "state a\nstate b [added]\nstart -> a\na -> b [added]\nb -> b \"retry\" [added]\nb -> end [added]"),
        ("entities", "entity a\nentity b [added]\na 1 -- * b [added]"),
        ("aws", "service a [icon: aws/s3]\nservice b [added, icon: aws/lambda]\na -> b [added]"),
        ("tree", "node a {\nnode b\nnode c [added]\n}"),
        ("sequence", "service a\nservice b [added]\na -> b [added]\nb ..> a [added]"),
    ] {
        let source = format!("{kind} \"T\" [delta]\n{body}");
        let svg = compiled(&source).svg;
        assert!(svg.contains(">Added<") && !svg.contains(">Removed<"), "{source}");
        // The sign of the legend, of the element and of the link.
        assert!(svg.matches(ADDED).count() >= 3, "{source}");
        assert_error(
            &source.replace(" [delta]", ""),
            first_change(&source),
            "only exists between two versions",
            "[delta]",
        );
        assert_error(
            &format!("{kind} \"T\" [delta]\n{}", body.replace(" [added]", "").replace("added, ", "")),
            (1, 1),
            "nothing changes",
            "`delta`",
        );
    }
}

/// The colour of what is added, in the light theme.
const ADDED: &str = "#12703F";

/// Where the first change of a source is written.
fn first_change(source: &str) -> (usize, usize) {
    let found = |(row, line): (usize, &str)| Some((row + 1, line.find("added")? + 1));
    source.lines().enumerate().find_map(found).unwrap()
}

#[test]
fn a_field_changes_in_its_table() {
    let model = |fields: &str| format!("entities \"T\" [delta]\nentity a\nentity b {{\n{fields}\n}}");
    let svg = compiled(&model("id uuid [key]\ntotal \"integer to numeric\" [changed]\na_id uuid [added, ref: a]")).svg;
    assert!(svg.contains(">Added<") && svg.contains(">Changed<") && !svg.contains(">Removed<"));
    // The relation follows the field that holds it, and a type can change without its relation.
    compiled(&model("a_id \"integer to uuid\" [changed, ref: a]"));
    let removed = "entities \"T\" [delta]\nentity a [removed]\nentity b {\na_id uuid [ref: a]\n}";
    assert_error(removed, (4, 17), "`a` is removed, and this link is not", "`[removed]`");
    compiled(&removed.replace("ref: a", "removed, ref: a"));
    let whole = "entities \"T\" [delta]\nentity b [added] {\nid uuid [added]\n}";
    assert_error(whole, (3, 1), "`b` is added with all its fields", "remove this one");
    let vague = "entities \"T\" [delta]\nentity b [changed] {\nid uuid\n}";
    assert!(compiled(vague).warnings[0].help.as_deref().unwrap().contains("fields that differ"));
}

#[test]
fn each_version_has_its_own_start() {
    let states = |first: &str, second: &str| {
        format!("states \"T\" [delta]\nstate a\nstate b\na -> b [changed]\nstart -> a {first}\nstart -> b {second}")
    };
    compiled(&states("[removed]", "[added]"));
    assert_error(&states("", "[added]"), (6, 1), "`start` already leads to a state", "a life starts once");
}

#[test]
fn both_versions_of_an_exchange_stand_apart() {
    let gap = |first: &str, second: &str| {
        let messages = format!("a -> b \"old call\" {first}\na -> b \"new call\" {second}\na -> b \"x\" [changed]");
        let svg = compiled(&format!("sequence \"T\" [delta]\nservice a\nservice b\n{messages}")).svg;
        position(&svg, "new call").1 - position(&svg, "old call").1
    };
    assert_eq!(gap("[added]", "[added]"), gap("", "[removed]"));
    assert!(gap("[removed]", "[added]") > gap("[added]", "[added]"));
}

#[test]
fn a_message_can_come_back() {
    compiled("sequence \"T\" [delta]\nservice a\nservice b\na -> b \"retry\"\na -> b \"retry\" [added]");
}

#[test]
fn the_legend_explains_the_changes_in_use() {
    let explains = |svg: &str, word: &str| svg.contains(&format!(">{word}<"));
    let svg = compiled(START).svg;
    assert!(explains(&svg, "Added") && explains(&svg, "Removed") && !explains(&svg, "Changed"));
    let svg = compiled("architecture \"T\" [delta]\nservice a\nservice b\na -> b \"v1 to v2\" [changed]").svg;
    assert!(!explains(&svg, "Added") && !explains(&svg, "Removed") && explains(&svg, "Changed"));
}

#[test]
fn a_change_keeps_the_composition() {
    let source = "architecture \"T\" [delta]\nservice a\nservice b [added]\nservice c\na -> b [added]\na -> c";
    let lock = compiled(source).lock;
    let options = Options { lock, ..Options::default() };
    let kept = |source: &str| compile(source, Path::new("."), &options).unwrap().lock.is_none();
    assert!(kept(source));
    assert!(kept(&source.replace("added", "removed")));
    assert!(!kept(&source.replace(" [delta]", "").replace(" [added]", "")), "a single version is another composition");
}

/// The abscissa and the ordinate of the text `name`.
fn position(svg: &str, name: &str) -> (f64, f64) {
    let line = svg.lines().find(|line| line.ends_with(&format!(">{name}</text>"))).unwrap();
    let value = |key: &str| line.split(&format!(" {key}=\"")).nth(1).unwrap().split('"').next().unwrap();
    (value("x").parse().unwrap(), value("y").parse().unwrap())
}

#[test]
fn the_new_version_stands_beside_the_old_one() {
    let source = "architecture \"T\" [delta]\nservice shop\nservice old [removed]\nservice new [added]\nstore orders\n\
                  service search\nservice mail\nshop -> old [removed]\nshop -> new [added]\nold -> orders [removed]\n\
                  new -> orders [added]\nshop -> search\norders -> mail";
    let svg = compiled(source).svg;
    let (old, new) = (position(&svg, "Old"), position(&svg, "New"));
    assert!(old.0 == new.0 || old.1 == new.1, "{old:?} {new:?}");
    assert!((old.0 - new.0).abs() + (old.1 - new.1).abs() < 400.0, "{old:?} {new:?}");
}

#[test]
fn a_sign_without_a_text_stands_on_its_link() {
    let sign = |source: &str| {
        let svg = compiled(source).svg;
        // The last sign drawn is the one of the link.
        let (_, rest) = svg.rsplit_once("<rect x=\"").unwrap();
        let (_, path) = svg.split_once("<path d=\"M").unwrap().1.split_once("<path d=\"M").unwrap();
        let number = |text: &str| -> f64 { text.split(['"', ' ', 'L']).next().unwrap().parse().unwrap() };
        let line = number(path.split_once(' ').unwrap().1);
        number(rest.split_once("y=\"").unwrap().1) + 10.0 - line
    };
    let source = "architecture \"T\" [delta]\nservice a\nservice b\na -> b [added]";
    assert_eq!(sign(source), 0.0);
    assert!(sign(&source.replace(" [added]", " \"reads\" [added]")) < -10.0);
}

#[test]
fn a_link_stays_in_the_group_of_its_ends() {
    let svg = compiled(include_str!("../examples/checkout-migration.trame")).svg;
    // The frame opens where a link goes through: once for the customer, the carrier and the card processor.
    assert_eq!(svg.matches("stroke-width=\"3\" stroke-linecap=\"butt\"").count(), 3);
}

/// The length of every straight dashed link, without its arrowheads.
fn dashed_lengths(svg: &str) -> Vec<f64> {
    let links = svg.lines().filter(|line| line.contains("stroke-dasharray"));
    let ends = links.filter_map(|line| line.split("d=\"M").nth(1)?.split('"').next()?.split_once('L'));
    let point = |text: &str| {
        let (x, y) = text.split_once(' ')?;
        Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
    };
    ends.filter_map(|(from, to)| point(from).zip(point(to))).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).collect()
}

/// The options that are not empty, between their brackets.
fn options(options: &[&str]) -> String {
    let options: Vec<&str> = options.iter().copied().filter(|option| !option.is_empty()).collect();
    if options.is_empty() { String::new() } else { format!("[{}]", options.join(", ")) }
}

/// The words of a kind, for the random sources.
struct Words {
    kind: &'static str,
    /// The keywords, with what each one always needs.
    elements: &'static [(&'static str, &'static str)],
    group: &'static str,
    links: &'static [&'static str],
}

const ARCHITECTURE: Words = Words {
    kind: "architecture",
    elements: &[("service", ""), ("service", ""), ("store", ""), ("queue", ""), ("person", ""), ("external", "")],
    group: "group",
    links: &["->", "->", "..>", "<->"],
};
const FLOWCHART: Words = Words {
    kind: "flowchart",
    elements: &[("step", ""), ("step", ""), ("decision", ""), ("event", ""), ("store", "")],
    group: "group",
    links: &["->", "->", "->", "..>"],
};
const AWS: Words = Words {
    kind: "aws",
    elements: &[("service", "icon: aws/lambda"), ("service", "icon: aws/s3"), ("person", ""), ("external", "")],
    group: "vpc",
    links: &["->", "->", "..>"],
};
const STATES: Words = Words { kind: "states", elements: &[("state", "")], group: "group", links: &["->"] };
const ENTITIES: Words = Words {
    kind: "entities",
    elements: &[("entity", "")],
    group: "group",
    links: &["1 -- *", "0..1 -- *", "* -- 1..*"],
};

const SWIMLANE: Words = Words {
    kind: "swimlane",
    elements: &[("step", ""), ("step", ""), ("decision", ""), ("event", ""), ("store", "")],
    group: "lane",
    links: &["->", "->", "..>"],
};

/// A connected diagram whose elements, links and groups have every fate that makes sense together.
fn random_delta(words: &Words, seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 3 + random.below(6);
    let has_lanes = words.group == "lane";
    let grouped = if !has_lanes && random.below(2) == 0 { 0 } else { 1 + random.below(count - 2) };
    let group = if grouped > 0 { random.pick(&["", "added", "removed", "changed"]) } else { "" };
    let links =
        if !["entities", "swimlane"].contains(&words.kind) && random.below(4) == 0 { ", links: curved" } else { "" };
    let mut source = format!("{} \"Random {seed}\" [delta{links}]\n", words.kind);
    let highlight = if words.kind != "aws" && random.below(3) == 0 { Some(random.below(count)) } else { None };
    let mut changes = Vec::new();
    for node in 0..count {
        // Every element of a swimlane is in a lane.
        if has_lanes && (node == 0 || node == grouped + 1) {
            let _ = writeln!(source, "lane l{node} \"Team {node}\" {{");
        }
        if grouped > 0 && node == 1 {
            let _ = writeln!(source, "{} g \"Shared platform\" {} {{", words.group, options(&[group]));
        }
        let change = match (group, (1..=grouped).contains(&node)) {
            ("removed", true) => "removed",
            ("added", true) => random.pick(&["added", "added", "changed", ""]),
            _ => random.pick(&["added", "removed", "changed", "", "", ""]),
        };
        let (role, needed) = words.elements[random.below(words.elements.len())];
        let title = random.pick(&["API", "Order service", "Identity provider", "Curated marts", "Web"]);
        let description = random.pick(&["", "description: \"PostgreSQL 14 to 17\"", "description: \"one per domain\""]);
        let highlight = if highlight == Some(node) { "highlight" } else { "" };
        let _ = writeln!(source, "{role} n{node} \"{title}\" {}", options(&[needed, highlight, change, description]));
        if grouped > 0 && node == grouped || has_lanes && (node == 0 || node == count - 1) {
            source.push_str("}\n");
        }
        changes.push(change);
    }
    let mut links = std::collections::BTreeSet::new();
    for node in 1..count {
        links.insert((random.below(node), node));
    }
    for _ in 0..random.below(count / 2 + 1) {
        links.insert((random.below(count), random.below(count)));
    }
    for (a, b) in links.into_iter().filter(|(a, b)| a != b) {
        let has = |change: &str| changes[a] == change || changes[b] == change;
        let change = match (has("added"), has("removed")) {
            (true, true) => continue,
            (true, false) => "added",
            (false, true) => "removed",
            (false, false) => random.pick(&["added", "removed", "changed", "", ""]),
        };
        let arrow = random.pick(words.links);
        let label = random.pick(&["", "", " \"writes\"", " \"POST /orders\"", " \"SOAP to REST\""]);
        let _ = writeln!(source, "n{a} {arrow} n{b}{label} {}", options(&[change]));
    }
    if !has_lanes && !["added", "removed", "changed"].iter().any(|word| source.contains(word)) {
        let (role, needed) = words.elements[0];
        let _ = writeln!(source, "{role} last {}", options(&["added", needed]));
    }
    source
}

/// The compiler audits its own output, so a success means a clean drawing.
fn compile_seeds(words: &Words, seeds: std::ops::Range<u64>) {
    for seed in seeds {
        let source = random_delta(words, seed);
        let first = compiled(&source);
        assert_eq!(common::unreadable(&first.svg, true), Vec::<String>::new(), "seed {seed}\n{source}");
        // Three dashes of 9 and the two spaces between them, or the link reads as a broken line.
        let shortest = dashed_lengths(&first.svg).into_iter().fold(f64::INFINITY, f64::min);
        assert!(shortest >= 3.0 * 9.0 + 2.0 * 7.0, "seed {seed} has a dashed link of {shortest}\n{source}");
        if seed % 8 == 0 {
            assert!(first.svg == compiled(&source).svg, "seed {seed} gives two drawings");
        }
    }
}

/// The numbers are those of the new version, beside the signs of what changes.
#[test]
fn what_is_removed_has_no_number() {
    for words in [&ARCHITECTURE, &AWS] {
        for seed in 0..6 {
            let source = random_delta(words, seed).replacen("[delta", "[delta, numbered", 1);
            let links =
                source.lines().filter(|line| words.links.iter().any(|link| line.contains(&format!(" {link} "))));
            let kept = links.filter(|line| !line.contains("[removed]")).count();
            if kept == 0 {
                continue;
            }
            let svg = compiled(&source).svg;
            assert!(svg.contains(&format!(">{kept}</text>")), "{source}");
            assert!(!svg.contains(&format!(">{}</text>", kept + 1)), "{source}");
        }
    }
}

macro_rules! seeds {
    ($($name:ident: $words:ident $seeds:expr),* $(,)?) => { $(#[test] fn $name() { compile_seeds(&$words, $seeds); })* };
}

seeds! {
    random_architectures_0: ARCHITECTURE 0..8,
    random_architectures_1: ARCHITECTURE 8..16,
    random_architectures_2: ARCHITECTURE 16..24,
    random_architectures_3: ARCHITECTURE 24..32,
    random_swimlanes: SWIMLANE 0..8,
    random_flowcharts: FLOWCHART 0..8,
    random_aws: AWS 0..8,
    random_states: STATES 0..8,
    random_entities: ENTITIES 0..8,
}
