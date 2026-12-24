//! Two versions of an architecture: what is refused, what the drawing guarantees, and random sources.

use std::fmt::Write;
use std::path::Path;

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
const START: &str = "architecture-delta \"T\"\nservice kept\nservice new added\nservice old removed\n";

#[test]
fn a_link_lives_as_long_as_its_ends() {
    let link = |line: &str| format!("{START}{line}");
    assert_error(&link("kept -> new"), (5, 1), "`new` is added, and this link is not", "`added`");
    assert_error(&link("kept -> new changed"), (5, 1), "`new` is added", "`added`");
    assert_error(&link("old -> kept \"x\""), (5, 1), "`old` is removed, and this link is not", "`removed`");
    assert_error(&link("new -> old added"), (5, 1), "`new` is added and `old` is removed", "never exist");
    assert_error(&link("kept -> new, old added"), (5, 1), "`old` is removed", "`removed`");
    compiled(&link("kept -> new added\nold -> kept removed"));
    let group = "architecture-delta \"T\"\nservice a\ngroup g added {\nservice b added\n}\na -> g";
    assert_error(group, (6, 1), "`g` is added", "`added`");
}

#[test]
fn a_group_takes_its_elements_away() {
    let group = |change: &str, element: &str| {
        format!("architecture-delta \"T\"\ngroup g {change} {{\nservice a {element}\n}}\nservice b changed")
    };
    assert_error(&group("removed", ""), (3, 9), "`a` stays in `g`, which is removed", "`removed`");
    assert_error(&group("removed", "added"), (3, 9), "`a` stays in `g`", "new version");
    assert_error(&group("added", "removed"), (3, 9), "`a` is removed from `g`", "old version");
    compiled(&group("removed", "removed"));
    // A new frame can gather elements that were already there.
    compiled(&group("added", ""));
    compiled(&group("changed", "removed"));
    let nested = "architecture-delta \"T\"\ngroup g removed {\ngroup h {\nservice a removed\n}\n}";
    assert_error(nested, (3, 7), "`h` stays in `g`", "`removed`");
}

#[test]
fn a_change_is_the_last_word_of_its_line() {
    let line = |line: &str| format!("architecture-delta \"T\"\nservice a\nservice b\n{line}");
    assert_error(&line("service c added title \"C\""), (4, 11), "`added` comes last", "end of the line");
    assert_error(&line("a -> b added \"REST\""), (4, 8), "`added` comes last", "end of the line");
    assert_error(&line("service c added removed"), (4, 17), "already `added`", "keep one");
    assert_error(&line("added service c"), (4, 1), "does not start a line", "write it last");
    assert_error(&line("group g {\nservice c\n} added"), (6, 3), "first line of the group", "added {");
    assert_error(&line("highlight a added"), (4, 13), "nothing is expected here", "one statement");
}

#[test]
fn the_words_are_checked() {
    let line = |line: &str| format!("architecture-delta \"T\"\nservice a\nservice b\n{line}");
    assert_error(&line("service c remove"), (4, 11), "unknown field `remove`", "`removed`");
    assert_error(&line("a -> b \"REST\" addded"), (4, 15), "`addded` is not a change", "`added`");
    assert_error(&line("a -> b new"), (4, 8), "`new` is not a change", "`added`, `removed` or `changed`");
    assert_error(&line("service c unchanged"), (4, 11), "never written", "remove it");
    assert_error(&line("a -> b unchanged"), (4, 8), "never written", "remove it");
    assert_error(&line("service added"), (4, 9), "word of the language", "`main-added`");
    assert_error(&line("legend removed \"Gone\""), (4, 8), "already explains `removed`", "remove this line");
}

#[test]
fn a_change_only_exists_between_two_versions() {
    let help = "`architecture-delta`";
    assert_error("architecture \"T\"\nservice a added", (2, 11), "between two versions", help);
    assert_error(
        "architecture \"T\"\nservice a\nservice b\na -> b \"x\" removed",
        (4, 12),
        "between two versions",
        help,
    );
    assert_error("sequence \"T\"\nservice a\nservice b\na -> b changed", (4, 8), "between two versions", help);
    // Elsewhere, these words are names like any other.
    compiled("architecture \"T\"\nservice added\nservice b\nadded -> b");
}

#[test]
fn a_diagram_without_any_change_is_refused() {
    let source = "\narchitecture-delta \"T\"\nservice a\nservice b\na -> b";
    assert_error(source, (2, 1), "nothing changes", "`architecture`");
    compiled(&format!("{source} added"));
}

#[test]
fn a_link_is_written_once() {
    let start = "architecture-delta \"T\"\nservice a\nservice b\na -> b \"REST\"\n";
    assert_error(&format!("{start}a -> b \"REST\" added"), (5, 1), "line 4 already draws this link", "once");
    let replaced = format!("{} removed\na -> b \"gRPC\" added", start.trim_end());
    assert!(compiled(&replaced).svg.contains(">gRPC<"));
}

#[test]
fn a_change_without_a_word_is_a_warning() {
    let warnings = |source: &str| compiled(source).warnings;
    let vague = "architecture-delta \"T\"\nstore a changed\nservice b\nb -> a changed";
    let found = warnings(vague);
    assert_eq!(found.iter().map(|warning| warning.span.unwrap().line).collect::<Vec<_>>(), [2, 4]);
    assert!(found[0].render("t.trame", vague).starts_with("warning: nothing tells the reader what changes"));
    let clear = "architecture-delta \"T\"\nstore a description \"14 to 17\" changed\nservice b\nb -> a \"HTTP to gRPC\" changed";
    assert!(warnings(clear).is_empty());
}

#[test]
fn the_legend_explains_the_changes_in_use() {
    let explains = |svg: &str, word: &str| svg.contains(&format!(">{word}<"));
    let svg = compiled(START).svg;
    assert!(explains(&svg, "Added") && explains(&svg, "Removed") && !explains(&svg, "Changed"));
    let svg = compiled("architecture-delta \"T\"\nservice a\nservice b\na -> b \"v1 to v2\" changed").svg;
    assert!(!explains(&svg, "Added") && !explains(&svg, "Removed") && explains(&svg, "Changed"));
}

#[test]
fn a_change_keeps_the_composition() {
    let source = "architecture-delta \"T\"\nservice a\nservice b added\nservice c\na -> b added\na -> c";
    let lock = compiled(source).lock;
    let options = Options { lock, ..Options::default() };
    let kept = |source: &str| compile(source, Path::new("."), &options).unwrap().lock.is_none();
    assert!(kept(source));
    assert!(kept(&source.replace("added", "removed")));
    assert!(!kept(&source.replace("-delta", "").replace(" added", "")), "another kind is another composition");
}

/// The abscissa and the ordinate of the text `name`.
fn position(svg: &str, name: &str) -> (f64, f64) {
    let line = svg.lines().find(|line| line.ends_with(&format!(">{name}</text>"))).unwrap();
    let value = |key: &str| line.split(&format!(" {key}=\"")).nth(1).unwrap().split('"').next().unwrap();
    (value("x").parse().unwrap(), value("y").parse().unwrap())
}

#[test]
fn the_new_version_stands_beside_the_old_one() {
    let source = "architecture-delta \"T\"\nservice shop\nservice old removed\nservice new added\nstore orders\n\
                  service search\nservice mail\nshop -> old removed\nshop -> new added\nold -> orders removed\n\
                  new -> orders added\nshop -> search\norders -> mail";
    let svg = compiled(source).svg;
    let (old, new) = (position(&svg, "Old"), position(&svg, "New"));
    assert!(old.0 == new.0 || old.1 == new.1, "{old:?} {new:?}");
    assert!((old.0 - new.0).abs() + (old.1 - new.1).abs() < 400.0, "{old:?} {new:?}");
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

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

/// A connected architecture whose elements, links and groups have every fate that makes sense together.
fn random_delta(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 3 + random.below(6);
    let grouped = if random.below(2) == 0 { 0 } else { 1 + random.below(count - 2) };
    let group = if grouped > 0 { random.pick(&["", "added", "removed", "changed"]) } else { "" };
    let mut source = format!("architecture-delta \"Random {seed}\"\n");
    if random.below(4) == 0 {
        source.push_str("links curved\n");
    }
    if random.below(3) == 0 {
        let _ = writeln!(source, "highlight n{}", random.below(count));
    }
    let mut changes = Vec::new();
    for node in 0..count {
        if grouped > 0 && node == 1 {
            let _ = writeln!(source, "group g title \"Shared platform\" {group} {{");
        }
        let change = match (group, (1..=grouped).contains(&node)) {
            ("removed", true) => "removed",
            ("added", true) => random.pick(&["added", "added", "changed", ""]),
            _ => random.pick(&["added", "removed", "changed", "", "", ""]),
        };
        let role = random.pick(&["service", "service", "store", "queue", "person", "external"]);
        let title = random.pick(&["API", "Order service", "Identity provider", "Curated marts", "Web"]);
        let description = random.pick(&["", " description \"PostgreSQL 14 to 17\"", " description \"one per domain\""]);
        let _ = writeln!(source, "{role} n{node} title \"{title}\"{description} {change}");
        if grouped > 0 && node == grouped {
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
        let arrow = random.pick(&["->", "->", "..>", "<->"]);
        let label = random.pick(&["", "", " \"writes\"", " \"POST /orders\"", " \"SOAP to REST\""]);
        let _ = writeln!(source, "n{a} {arrow} n{b}{label} {change}");
    }
    if !source.lines().any(|line| [" added", " removed", " changed"].iter().any(|word| line.contains(word))) {
        source.push_str("service last added\n");
    }
    source
}

/// The compiler audits its own output, so a success means a clean drawing.
fn compile_seeds(seeds: std::ops::Range<u64>) {
    for seed in seeds {
        let source = random_delta(seed);
        let first = compiled(&source);
        // Three dashes of 9 and the two spaces between them, or the link reads as a broken line.
        let shortest = dashed_lengths(&first.svg).into_iter().fold(f64::INFINITY, f64::min);
        assert!(shortest >= 3.0 * 9.0 + 2.0 * 7.0, "seed {seed} has a dashed link of {shortest}\n{source}");
        if seed % 8 == 0 {
            assert!(first.svg == compiled(&source).svg, "seed {seed} gives two drawings");
        }
    }
}

macro_rules! seeds {
    ($($name:ident: $seeds:expr),* $(,)?) => { $(#[test] fn $name() { compile_seeds($seeds); })* };
}

seeds! {
    random_deltas_0: 0..8,
    random_deltas_1: 8..16,
    random_deltas_2: 16..24,
    random_deltas_3: 24..32,
}
