//! Two sources in one drawing: what is said of each change, what is refused, and random pairs of versions.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;
use std::process::{Command, Output};

use common::Random;
use trame::{Diagnostic, Difference, Version, diff};

fn merged(before: &str, after: &str) -> Difference {
    match diff(before, after) {
        Ok(difference) => difference.unwrap_or_else(|| panic!("nothing changes\n{before}\n{after}")),
        Err((_, error)) => panic!("{}\n{before}\n{after}", error.render("test.trame", after)),
    }
}

fn compiled(source: &str) -> String {
    common::drawn(source).unwrap_or_else(|problem| panic!("{problem}"))
}

/// Merges the bodies of two diagrams, and checks the body that comes out.
fn assert_merged(kind: &str, before: &str, after: &str, expected: &str) {
    let warnings = assert_merged_with_warnings(kind, before, after, expected);
    assert!(warnings.is_empty(), "{warnings:?}");
}

fn assert_merged_with_warnings(kind: &str, before: &str, after: &str, expected: &str) -> Vec<Diagnostic> {
    let source = |body: &str| format!("{kind} \"T\"\n{body}");
    let Difference { source, warnings } = merged(&source(before), &source(after));
    let trimmed = |text: &str| text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    assert_eq!(trimmed(&source), trimmed(&format!("{kind} \"T\" [delta]\n{expected}")));
    compiled(&source);
    warnings
}

fn error(before: &str, after: &str) -> (Version, Diagnostic) {
    diff(before, after).expect_err("these sources cannot be compared")
}

#[test]
fn a_chain_is_compared_link_by_link() {
    assert_merged(
        "flowchart",
        "step pick\nstep pack\nstep ship\npick -> pack -> ship",
        "step pick\nstep pack\nstep weigh\nstep ship\npick -> pack -> weigh -> ship",
        "step pick
         step pack
         step weigh [added]
         step ship
         pick -> pack
         pack -> ship [removed]
         pack -> weigh [added]
         weigh -> ship [added]",
    );
}

#[test]
fn elements_and_links_come_and_go() {
    assert_merged(
        "architecture",
        "service shop\nservice old\nstore orders\nshop -> old \"REST\"\nold -> orders",
        "service shop\nservice new\nstore orders\nshop -> new \"REST\"\nnew -> orders",
        "service shop
         service old [removed]
         service new [added]
         store orders
         shop -> old \"REST\" [removed]
         old -> orders [removed]
         shop -> new \"REST\" [added]
         new -> orders [added]",
    );
}

#[test]
fn a_change_says_what_it_is() {
    let elements = |before: &str, after: &str, expected: &str| {
        assert_merged("architecture", &format!("service b\n{before}"), &format!("service b\n{after}"), &{
            format!("service b\n{expected}")
        });
    };
    let changed = |note: &str| format!("service a [changed, description: \"{note}\"]");
    elements(
        "service a [description: \"PostgreSQL 14\"]",
        "service a [description: \"PostgreSQL 17\"]",
        &changed("PostgreSQL 14 to 17"),
    );
    elements("service a [description: \"Java\"]", "service a [description: \"Rust\"]", &changed("Java to Rust"));
    elements("service a [description: \"Java\"]", "service a", &changed("no longer Java"));
    elements("service a", "service a [description: \"Java\"]", &changed("Java"));
    // A sentence twice as long would say less.
    let sentence = "keeps the orders of the last ten years";
    elements(
        "service a [description: \"keeps every order\"]",
        &format!("service a [description: \"{sentence}\"]"),
        &changed(sentence),
    );
    elements("store a", "service a", &changed("store to service"));
    elements(
        "service a [icon: aws/lambda]",
        "service a [icon: aws/fargate]",
        "service a [changed, icon: aws/fargate, description: \"lambda to fargate\"]",
    );
    elements(
        "service a \"Billing\" [description: \"Java\"]",
        "service a \"Payments\" [description: \"Java\"]",
        "service a \"Payments\" [changed, description: \"was Billing, Java\"]",
    );
    elements(
        "service a\na -> b \"SOAP\"",
        "service a\na -> b \"REST\"",
        "service a\na -> b \"SOAP to REST\" [changed]",
    );
    elements("service a\na -> b", "service a\na ..> b", "service a\na -> b [removed]\na ..> b [added]");
}

#[test]
fn elements_move_between_groups() {
    let warnings = assert_merged_with_warnings(
        "architecture",
        "group old {\nservice a\nservice b\n}\ngroup kept {\nservice c\n}\na -> c",
        "group kept {\nservice c\nservice a\n}\ngroup new {\nservice b\n}\na -> c",
        "group kept {
         service c
         service a [changed, description: \"moved from Old\"]
         }
         group new [added] {
         service b
         }
         a -> c",
    );
    assert_eq!(warnings.iter().map(|warning| warning.span.unwrap().line).collect::<Vec<_>>(), [2]);
    assert!(warnings[0].message.contains("this group is gone"), "{warnings:?}");
    assert_merged(
        "architecture",
        "service a\ngroup g \"Finance\" {\nservice b\n}",
        "group g \"Accounting\" {\nservice b\nservice a\n}",
        "group g \"Finance to Accounting\" [changed] {
         service b
         service a [changed, description: \"moved to Accounting\"]
         }",
    );
}

#[test]
fn a_removed_group_takes_what_it_holds() {
    assert_merged(
        "architecture",
        "service a\ngroup g {\nservice b [highlight]\ngroup h {\nservice c\n}\n}\na -> g\nb -> c",
        "service a\ngroup h {\nservice c\n}",
        "service a
         group g [removed] {
         service b [removed]
         }
         a -> g [removed]
         b -> c [removed]
         group h {
         service c
         }",
    );
}

#[test]
fn fields_change_in_their_table() {
    assert_merged(
        "entities",
        "entity a\nentity b {\nid uuid [key]\ntotal integer\npaid_at timestamp\nnote text\na_id uuid [ref: a]\n}",
        "entity a\nentity c\nentity b {\nid uuid [key]\ntotal numeric\nnote text [null]\na_id uuid [ref: c]\n}",
        "entity a
         entity c [added]
         entity b {
         id uuid [key]
         total \"integer to numeric\" [changed]
         paid_at timestamp [removed]
         note text [changed, null]
         a_id uuid [removed, ref: a]
         a_id uuid [added, ref: c]
         }",
    );
    // Two fields can hold the same relation, and only one of them is new.
    assert_merged(
        "entities",
        "entity a\nentity b {\nhome uuid [ref: a]\n}\na 1 -- * b \"owns\"",
        "entity a\nentity b {\nhome uuid [ref: a]\nwork uuid [ref: a]\n}\na 1 -- 1..* b \"owns\"",
        "entity a
         entity b {
         home uuid [ref: a]
         work uuid [added, ref: a]
         }
         a 1 -- * b \"owns\" [removed]
         a 1 -- 1..* b \"owns\" [added]",
    );
}

#[test]
fn messages_keep_their_order() {
    let start = "service a\nservice b\n";
    let sequence = |before: &str, after: &str, expected: &str| {
        assert_merged(
            "sequence",
            &format!("{start}{before}"),
            &format!("{start}{after}"),
            &format!("{start}{expected}"),
        );
    };
    sequence(
        "a -> b \"one\"\na -> b \"two\"\nb ..> a \"three\"",
        "a -> b \"one\"\na -> a \"check\"\na -> b \"2\"\nb ..> a \"three\"\na -> b \"one\"",
        "a -> b \"one\"
         a -> a \"check\" [added]
         a -> b \"two to 2\" [changed]
         b ..> a \"three\"
         a -> b \"one\" [added]",
    );
    sequence(
        "opt \"cached\" {\na -> b \"x\"\n}\nsection \"Old\" {\na -> b \"y\"\n}",
        "a -> b \"z\"\nalt \"paid\" {\na -> b \"x\"\n} else {\nb -> a \"no\"\n}\nsection \"New\" {\na -> b \"y\"\na -> b \"end\"\n}",
        "opt \"cached\" {
         a -> b \"x\" [removed]
         }
         a -> b \"z\" [added]
         alt \"paid\" {
         a -> b \"x\" [added]
         } else {
         b -> a \"no\" [added]
         }
         section \"Old to New\" {
         a -> b \"y\"
         a -> b \"end\" [added]
         }",
    );
}

#[test]
fn the_other_kinds_are_compared_too() {
    assert_merged(
        "states",
        "state a\nstate b\nstart -> a\na -> b\nb -> end",
        "state a\nstate b\nstart -> b\na -> b\nb -> end",
        "state a\nstate b\nstart -> a [removed]\nstart -> b [added]\na -> b\nb -> end",
    );
    assert_merged(
        "swimlane",
        "lane l {\nstep a\n}\nlane m {\nstep b\nstep c\n}\na -> b",
        "lane l {\nstep a\nstep b\n}\nlane m {\nstep c\n}\na -> b",
        "lane l {\nstep a\nstep b [changed, description: \"moved from M\"]\n}\nlane m {\nstep c\n}\na -> b",
    );
    assert_merged(
        "flowchart",
        "step a\nstep c\na -> c",
        "step a\ndecision b\nstep c\na -> b, c",
        "step a\ndecision b [added]\nstep c\na -> b [added]\na -> c",
    );
    assert_merged(
        "aws",
        "vpc v {\nservice a [icon: aws/s3]\n}",
        "vpc v {\nservice a [icon: aws/s3]\nservice b [icon: aws/lambda]\n}",
        "vpc v {\nservice a [icon: aws/s3]\nservice b [added, icon: aws/lambda]\n}",
    );
}

#[test]
fn a_tree_keeps_its_branches() {
    // Going up a level is a move. What arrives in a new element has the link to say it.
    assert_merged(
        "tree",
        "node a {\nnode b [description: \"Lead\"] {\nnode c\nnode d\nnode e\n}\nnode f\n}",
        "node a {\nnode b [description: \"Head\"] {\nnode c\n}\nnode d\nnode f {\nnode g\n}\n}",
        "node a {
         node b [changed, description: \"Lead to Head\"] {
         node c
         node e [removed]
         }
         node d [changed, description: \"moved from B\"]
         node f {
         node g [added]
         }
         }",
    );
    // What a removed element held goes away with it, except what is still there.
    assert_merged(
        "tree",
        "node a {\nnode b {\nnode c {\nnode d\n}\n}\nnode e\n}",
        "node a {\nnode e {\nnode d\n}\n}",
        "node a {
         node b [removed] {
         node c [removed]
         }
         node e {
         node d [changed, description: \"moved from C\"]
         }
         }",
    );
    let (_, root) = error("tree \"T\"\nnode a {\nnode c\n}", "tree \"T\"\nnode b {\nnode c\n}");
    assert!(root.message.contains("a tree has one root"), "{root:?}");
}

#[test]
fn the_first_line_is_the_one_of_the_new_version() {
    let before = "architecture \"Old\" [subtitle: \"x\", legend-dashed: \"later\"]\nservice a\nservice b\na ..> b";
    let after = "architecture \"New\" [theme: dark]\nservice a\nservice b\na -> b\ngrid {\na b\n}";
    let source = merged(before, after).source;
    assert_eq!(source.lines().next(), Some("architecture \"New\" [delta, theme: dark, legend-dashed: \"later\"]"));
    assert!(!source.contains("grid"));
    compiled(&source);
}

#[test]
fn a_link_that_the_new_version_cannot_hold_is_a_warning() {
    let before = "architecture \"T\"\nservice a\nservice c\ngroup g {\nservice b\n}\na -> g";
    let after = "architecture \"T\"\nservice c\ngroup g {\nservice b\nservice a\n}";
    let Difference { source, warnings } = merged(before, after);
    assert!(!source.contains("->"));
    assert_eq!(warnings.iter().map(|warning| warning.span.unwrap().line).collect::<Vec<_>>(), [7]);
    assert!(warnings[0].message.contains("this link is gone"), "{warnings:?}");
}

#[test]
fn what_a_reader_would_not_see_is_no_change() {
    let before = "architecture \"T\"\n# comment\nservice a\nservice b\nservice c\na -> b, c \"x\"";
    let after = "architecture \"T\"\nservice c\nservice b \"B\"\nservice a [highlight]\na -> c \"x\"\na -> b \"x\"\ngrid {\na b c\n}";
    assert!(diff(before, before).unwrap().is_none());
    assert!(diff(before, after).unwrap().is_none());
}

#[test]
fn some_sources_cannot_be_compared() {
    let source = "architecture \"T\"\nservice a\nservice b";
    let assert_error = |before: &str, after: &str, version: Version, message: &str, help: &str| {
        let (found, error) = error(before, after);
        assert_eq!(found, version, "{error:?}");
        assert!(error.message.contains(message) && error.span.is_some(), "{error:?}");
        assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
    };
    assert_error("architecture \"T\"\nservice a\na -> c", source, Version::Before, "`c` is not declared", "");
    assert_error(source, "architecture \"T\"\nservise a", Version::After, "`servise` is not", "`service`");
    assert_error(source, "flowchart \"T\"\nstep a", Version::After, "this is `flowchart`", "same kind");
    let delta = "architecture \"T\" [delta]\nservice a [added]";
    assert_error(source, delta, Version::After, "already shows two versions", "`trame build`");
    let timeline = "timeline \"T\"\nevent 1998 \"a\"\nevent 2004 \"b\"";
    assert_error(timeline, timeline, Version::Before, "`timeline` has no `delta`", "`architecture`, `flowchart`");
    let (_, unseen) = error("architecture \"T\"\ngroup g {\nservice a\nservice b\n}", source);
    assert!(unseen.message.contains("a group that went away around its elements"), "{unseen:?}");
    let group = "architecture \"T\"\nservice b\ngroup a {\nservice c\n}";
    assert_error(source, group, Version::After, "`a` was an element, and is now a group", "a name of its own");
}

/// Both versions of the examples that show two of them.
#[test]
fn the_examples_can_be_split_and_merged_again() {
    let mut count = 0;
    for entry in std::fs::read_dir("examples").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "trame") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        if !source.lines().any(|line| line.contains("[delta")) {
            continue;
        }
        let (before, after) = (version(&source, "added"), version(&source, "removed"));
        let merged = merged(&before, &after);
        assert_eq!(structure(&version(&merged.source, "removed")), structure(&after), "{}", path.display());
        assert!(merged.warnings.is_empty(), "{}: {:?}", path.display(), merged.warnings);
        count += 1;
    }
    assert!(count >= 6, "only {count} examples have two versions");
}

/// One version of a source that has two: nothing in it is `absent`, and nothing changes.
fn version(source: &str, absent: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    // The depth of the removed block, and whether each open block has kept something.
    let mut skipped = 0;
    let mut open: Vec<usize> = Vec::new();
    for line in source.lines().map(str::trim) {
        let has = |word: &str| options_of(line).iter().any(|option| option == word);
        let (opens, closes) = (line.ends_with('{'), line.starts_with('}'));
        if skipped > 0 || has(absent) {
            skipped += usize::from(opens);
            skipped -= usize::from(closes && skipped > 0);
            continue;
        }
        if closes && open.pop().is_some_and(|start| start == lines.len()) {
            // Every message of this fragment belongs to the other version. A table and an element can do without a block.
            let opening = lines.pop().unwrap();
            let can_be_empty = |line: &&str| ["entity", "node"].iter().any(|word| line.starts_with(word));
            lines.extend(opening.strip_suffix('{').filter(can_be_empty).map(str::to_owned));
            if opens {
                panic!("the test does not know how to empty a case: {line}");
            }
            continue;
        }
        lines.push(without_changes(line));
        if opens {
            open.push(lines.len());
        }
    }
    let used = lines.iter().any(|line| line.contains("..>") || line.contains("<..>"));
    let first = lines.iter_mut().find(|line| !line.is_empty() && !line.starts_with('#')).unwrap();
    if !used && first.contains("legend-dashed") {
        *first = first.split(" [").next().unwrap().to_owned();
    }
    lines.join("\n")
}

/// The options at the end of a line, outside of its texts.
fn options_of(line: &str) -> Vec<String> {
    let mut outside = String::new();
    line.split('"').step_by(2).for_each(|part| outside += part);
    let options =
        outside.rsplit_once('[').and_then(|(_, rest)| rest.split_once(']')).map_or("", |(options, _)| options);
    options.split(',').map(|option| option.trim().to_owned()).collect()
}

fn without_changes(line: &str) -> String {
    let mut line = line.to_owned();
    for change in ["delta", "added", "removed", "changed"] {
        for (written, left) in [("[{}, ", "["), (", {}", ""), (" [{}]", "")] {
            // Only what is outside of the texts.
            let parts: Vec<String> = line.split('"').map(str::to_owned).collect();
            let replaced = parts.iter().enumerate().map(|(index, part)| match index % 2 {
                0 => part.replace(&written.replace("{}", change), left),
                _ => part.clone(),
            });
            line = replaced.collect::<Vec<_>>().join("\"");
        }
    }
    line
}

/// What a source declares and links, whatever its order: each name with the group it is in, each field, each link.
fn structure(source: &str) -> BTreeSet<String> {
    let mut open: Vec<String> = Vec::new();
    let mut found = BTreeSet::new();
    let lines = source.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
    for line in lines.skip(1) {
        if line.starts_with('}') {
            open.pop();
        }
        let words: Vec<&str> = line.split(['"', '[', '{']).next().unwrap().split_whitespace().collect();
        let is_link = |word: &&str| ["->", "->>", "..>", "<->", "<..>", "--"].contains(word);
        if let Some(at) = words.iter().position(is_link) {
            let ends = |words: &[&str]| words.join(" ").split(", ").map(str::to_owned).collect::<Vec<_>>();
            for from in ends(&words[..at]) {
                found.extend(ends(&words[at + 1..]).iter().map(|to| format!("{from} {} {to}", words[at])));
            }
        } else if let Some(name) = words.get(1).or(words.first()).filter(|_| !line.starts_with('}')) {
            // The type of a field is not its name, and a fragment has none.
            let is_field = open.last().is_some_and(|block| block.starts_with("entity"));
            found.insert(format!("{} in {:?}", if is_field { words[0] } else { name }, open.last()));
        }
        if line.ends_with('{') {
            open.push(words.join(" "));
        }
    }
    found
}

fn trame(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_trame")).arg("diff").args(arguments).output().unwrap()
}

#[test]
fn the_command_writes_the_drawing_next_to_the_new_version() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("diff");
    let out = folder.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let path = |name: &str| folder.join(name).display().to_string();
    std::fs::write(path("v1.trame"), "architecture \"T\"\nservice a\nservice b").unwrap();
    std::fs::write(path("v2.trame"), "architecture \"T\"\nservice a\nservice b\na -> b").unwrap();
    let (v1, v2) = (path("v1.trame"), path("v2.trame"));

    let output = trame(&[&v1, &v2]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), path("v2.diff.svg"));
    let output = trame(&[&v1, &v2, "--png", "--out", &path("out")]);
    assert!(output.status.success() && out.join("v2.diff.png").exists() && out.join("v2.diff.svg").exists());

    let output = trame(&[&v1, &v2, "--source"]);
    let source = String::from_utf8(output.stdout).unwrap();
    assert_eq!(source, "architecture \"T\" [delta]\n\nservice a\nservice b\na -> b [added]\n");

    let output = trame(&[&v1, &v1, "--source"]);
    assert!(output.status.success() && output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).unwrap().starts_with("nothing changes between"));

    std::fs::write(path("wrong.trame"), "architecture \"T\"\nservice a\na -> b").unwrap();
    let output = trame(&[&path("wrong.trame"), &v2]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("wrong.trame:3:6"));
    assert!(!folder.join("v2.trame.lock").exists() && !folder.join("v2.diff.trame.lock").exists());
}

/// The words of a kind, for the random sources.
struct Words {
    kind: &'static str,
    elements: &'static [&'static str],
    /// What an element always needs.
    option: &'static str,
    group: &'static str,
    links: &'static [&'static str],
}

const GRAPHS: [Words; 6] = [
    Words {
        kind: "architecture",
        elements: &["service", "store", "queue"],
        option: "",
        group: "group",
        links: &["->", "..>", "<->"],
    },
    Words { kind: "flowchart", elements: &["step", "decision"], option: "", group: "group", links: &["->", "..>"] },
    Words { kind: "aws", elements: &["service"], option: "icon: aws/lambda", group: "vpc", links: &["->", "..>"] },
    Words { kind: "states", elements: &["state"], option: "", group: "group", links: &["->"] },
    Words { kind: "entities", elements: &["entity"], option: "", group: "group", links: &["1 -- *", "* -- 1..*"] },
    Words { kind: "swimlane", elements: &["step", "store"], option: "", group: "lane", links: &["->", "..>"] },
];

/// Some of six elements in up to three groups, some of the links between them. Two of them share most of it.
fn random_graph(words: &Words, random: &mut Random) -> String {
    let mut source = format!("{} \"Random\"\n", words.kind);
    let has_lanes = words.group == "lane";
    let homes: Vec<Option<usize>> = (0..6)
        .map(|node| match random.below(8) {
            0 => None,
            1 | 2 => Some(random.below(4)),
            _ => Some(node / 2),
        })
        .collect();
    let element = |node: usize, random: &mut Random| {
        let name = format!("{} n{node}", words.elements[random.below(8) % 7 % words.elements.len()]);
        if words.kind == "entities" && random.below(2) == 0 {
            let mut fields = String::new();
            for field in 0..1 + random.below(3) {
                let target = random.below(6);
                let has_target = homes[target].is_some() && random.below(3) == 0;
                let option = if has_target { format!("[ref: n{target}]") } else { String::new() };
                let _ = writeln!(fields, "f{field} {} {option}", random.pick(&["uuid", "text", "\"two words\"", ""]));
            }
            return format!("{name} {{\n{fields}}}\n");
        }
        let title = random.pick(&["", "", "", " \"Order API\""]);
        let description = random.pick(&["", "", "description: \"one\"", "description: \"it says \\\"two\\\"\""]);
        let options: Vec<&str> = [words.option, description].into_iter().filter(|option| !option.is_empty()).collect();
        format!(
            "{name}{title} {}\n",
            if options.is_empty() { String::new() } else { format!("[{}]", options.join(", ")) }
        )
    };
    let is_nested = !has_lanes && random.below(3) == 0;
    let mut groups = Vec::new();
    for group in (0..if has_lanes { 4 } else { 3 }).filter(|group| homes.contains(&Some(*group))) {
        let _ = writeln!(source, "{} g{group} {{", words.group);
        (0..6).filter(|node| homes[*node] == Some(group)).for_each(|node| source += &element(node, random));
        source += if is_nested { "" } else { "}\n" };
        groups.push(group);
    }
    source += &"}\n".repeat(if is_nested { groups.len() } else { 0 });
    if !has_lanes {
        (0..6).filter(|node| homes[*node] == Some(3)).for_each(|node| source += &element(node, random));
    }
    if words.kind == "states" {
        let first = homes.iter().position(Option::is_some).unwrap_or(0);
        let _ = writeln!(source, "start -> n{first}\nn{first} -> end");
    }
    for from in 0..6 {
        let to = (from + 1 + random.below(2)) % 6;
        if homes[from].is_some() && homes[to].is_some() && random.below(5) > 0 {
            let label = random.pick(&["", "", " \"writes\"", " \"POST /orders\""]);
            let _ = writeln!(source, "n{from} {} n{to}{label}", words.links[random.below(8) % 5 % words.links.len()]);
        }
        // An element and a group that holds it cannot be linked.
        let group = groups.first().filter(|_| !["entities", "swimlane", "states"].contains(&words.kind));
        if let Some(group) = group.filter(|group| homes[from] == Some(3) && random.below(2) == 0 && **group < 3) {
            let _ = writeln!(source, "n{from} -> g{group}");
        }
    }
    source
}

fn random_sequence(random: &mut Random) -> String {
    fn messages(random: &mut Random, depth: usize) -> String {
        let mut source = String::new();
        for index in 0..1 + random.below(4) {
            let (from, to) = (random.below(3), random.below(3));
            let (arrow, label) = (random.pick(&["->", "..>", "->>"]), random.pick(&["one", "two", "three"]));
            let _ = writeln!(source, "p{from} {arrow} p{to} \"{label}\"");
            if depth < 2 && index == 1 && random.below(2) == 0 {
                let word = random.pick(&["alt", "opt", "loop"]);
                let _ = write!(source, "{word} \"{}\" {{\n{}}}", random.pick(&["a", "b"]), messages(random, depth + 1));
                if word == "alt" && random.below(3) > 0 {
                    let guard = random.pick(&["", "\"c\"", "\"d\""]);
                    let _ = write!(source, " else {guard} {{\n{}}}", messages(random, depth + 1));
                }
                source.push('\n');
            }
        }
        source
    }
    let mut source = "sequence \"Random\"\nservice p0\nstore p1\nservice p2\n".to_owned();
    source += &messages(random, 0);
    for title in ["First", "Second", "Third"] {
        if random.below(2) == 0 {
            let _ = write!(source, "section \"{title}\" {{\n{}}}\n", messages(random, 1));
        }
    }
    source
}

/// Only the messages of a sequence, in their order.
fn exchange(source: &str) -> Vec<String> {
    let lines = source.lines().map(str::trim).filter(|line| line.starts_with('p'));
    lines.map(|line| line.split('"').next().unwrap().trim().to_owned()).collect()
}

/// Whether the source is one that the compiler accepts, which a random one may not be.
fn is_valid(source: &str) -> bool {
    diff(source, source).is_ok()
}

#[test]
fn random_graphs_have_a_difference() {
    let mut count = 0;
    for (index, words) in GRAPHS.iter().enumerate() {
        for seed in 0..400 {
            let random = &mut Random((seed * 31 + index as u64).wrapping_mul(0x9E37_79B9) + 3);
            let (before, after) = (random_graph(words, random), random_graph(words, random));
            if !is_valid(&before) || !is_valid(&after) {
                continue;
            }
            count += 1;
            let Difference { source, .. } = merged(&before, &after);
            let kept = version(&source, "removed");
            assert_eq!(structure(&kept), structure(&after), "{before}\n{after}\n{source}");
            assert!(is_valid(&kept), "{kept}");
        }
    }
    assert!(count > 1200, "only {count} pairs are valid");
}

#[test]
fn random_sequences_have_a_difference() {
    for seed in 0..600 {
        let random = &mut Random((seed + 7_u64).wrapping_mul(0x9E37_79B9) + 3);
        let (before, after) = (random_sequence(random), random_sequence(random));
        let Difference { source, .. } = merged(&before, &after);
        let without = |absent: &str| {
            let lines = source.lines().filter(|line| !options_of(line).iter().any(|option| option == absent));
            exchange(&lines.collect::<Vec<_>>().join("\n"))
        };
        assert_eq!(without("removed"), exchange(&after), "{before}\n{after}\n{source}");
        assert_eq!(without("added"), exchange(&before), "{before}\n{after}\n{source}");
    }
}

/// A tree whose elements stand anywhere under the same root.
fn random_tree(random: &mut Random) -> String {
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); 14];
    let mut present = vec![0];
    for id in 1..14 {
        if random.below(4) > 0 {
            held[random.pick(&present)].push(id);
            present.push(id);
        }
    }
    fn write(id: usize, held: &[Vec<usize>], source: &mut String) {
        let _ = write!(source, "node n{id}");
        if !held[id].is_empty() {
            source.push_str(" {\n");
            held[id].iter().for_each(|&child| write(child, held, source));
            source.push('}');
        }
        source.push('\n');
    }
    let mut source = "tree \"T\"\n".to_owned();
    write(0, &held, &mut source);
    source
}

#[test]
fn random_trees_have_a_difference() {
    for seed in 0..100 {
        let random = &mut Random(u64::wrapping_mul(seed, 0x9E37_79B9) + 3);
        let (before, after) = (random_tree(random), random_tree(random));
        if structure(&before) == structure(&after) {
            continue;
        }
        let source = merged(&before, &after).source;
        assert_eq!(structure(&version(&source, "removed")), structure(&after), "{before}\n{after}\n{source}");
        let names = |source: &str| -> BTreeSet<String> {
            structure(source).iter().map(|line| line.split(' ').next().unwrap().to_owned()).collect()
        };
        // An added element can hold some that were already there.
        assert!(names(&before).is_subset(&names(&source)), "{before}\n{after}\n{source}");
        compiled(&source);
    }
}

/// The whole way to the drawing, whose compiler audits its own output.
fn draw(kind: usize) {
    let pairs = (1000..).filter_map(|seed: u64| {
        let random = &mut Random((seed * 31 + kind as u64).wrapping_mul(0x9E37_79B9) + 3);
        let pair = (random_graph(&GRAPHS[kind], random), random_graph(&GRAPHS[kind], random));
        (is_valid(&pair.0) && is_valid(&pair.1)).then_some(pair)
    });
    for (before, after) in pairs.take(4) {
        compiled(&merged(&before, &after).source);
    }
}

macro_rules! drawings {
    ($($name:ident: $kind:expr),* $(,)?) => { $(#[test] fn $name() { draw($kind); })* };
}

drawings! {
    random_architectures: 0,
    random_flowcharts: 1,
    random_aws: 2,
    random_states: 3,
    random_entities: 4,
    random_swimlanes: 5,
}

#[test]
fn random_sequences_are_drawn() {
    for seed in 2000..2010 {
        let random = &mut Random(u64::wrapping_mul(seed, 0x9E37_79B9) + 3);
        compiled(&merged(&random_sequence(random), &random_sequence(random)).source);
    }
}

#[test]
fn phases_keep_what_they_lose() {
    let before = "lane team {\n  step ask\n  step check\n  step pay\n}\nask -> check\ncheck -> pay\nphase \"Approval\" { ask check }\n";
    let after =
        "lane team {\n  step ask\n  step pay\n}\nask -> pay\nphase \"Approval\" { ask }\nphase \"Payment\" { pay }\n";
    let merged = merged(&format!("swimlane \"T\"\n{before}"), &format!("swimlane \"T\"\n{after}")).source;
    let phases = "phase \"Approval\" {\n  ask check\n}\n\nphase \"Payment\" {\n  pay\n}\n";
    assert!(merged.ends_with(phases), "{merged}");
    assert!(compiled(&merged).contains("Approval"));
}
