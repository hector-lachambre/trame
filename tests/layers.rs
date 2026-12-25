//! Layers: what their author sees when a source is wrong, and what every drawing guarantees.

mod common;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use common::{Random, Text, drawn, texts};
use trame::{Compiled, Options, compile, diff, grid};

fn compiled(source: &str) -> Compiled {
    let compiled = compile(source, Path::new("."), &Options::default());
    let compiled = compiled.unwrap_or_else(|error| panic!("{}\n{source}", error.render("t.trame", source)));
    assert!(compiled.lock.is_none(), "nothing is searched, so there is nothing to keep");
    compiled
}

/// The body starts on the second line of the source.
fn svg(body: &str) -> String {
    drawn(&format!("layers \"T\"\n{body}")).unwrap_or_else(|problem| panic!("{problem}"))
}

fn assert_error(body: &str, line: usize, message: &str, help: &str) {
    let source = format!("layers \"T\"\n{body}");
    let error = compile(&source, Path::new("."), &Options::default()).expect_err(&source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn a_stack_is_made_of_layers() {
    assert_error("", 1, "has no layer", "`layer data { component database }`");
    assert_error("across security", 1, "has no layer", "from the top one to the lowest one");
    assert_error("component a", 2, "outside the layers", "`layer data { component a }`");
    assert_error("layer a {\n  layer b\n}", 3, "`b` is inside the layer `a`", "close the first one");
    assert_error("layer a {\n  across b\n}", 3, "`b` is inside the layer `a`", "close the first one");
    assert_error("layer a {\n  component b {\n  }\n}", 3, "cannot hold anything", "braces");
    assert_error("layer a {\n  component b", 2, "never closed", "}");
    assert_error("layer a {\n  component b\n}\nlayer b", 5, "declared twice", "own name");
    assert_error("layer", 2, "expected the name of the layer", "layer finance");
    let three = "layer a\nacross b\nacross c\nacross d";
    assert_error(three, 5, "only 2 layers can stand beside", "make `d` an ordinary `layer`");
}

#[test]
fn a_stack_has_only_layers_and_components() {
    assert_error("layer a\nlayer b\na -> b", 4, "no links", "each layer uses the one under it");
    assert_error("group a {\n}", 2, "not a statement", "`layer data { … }`");
    assert_error("layer a\ngrid {\n  a\n}", 3, "not a statement", "the order of the source");
    assert_error("service a", 2, "not a statement of `layers`", "`component`");
    assert_error("layer a {\n  componnet b\n}", 3, "not a statement", "`component`");
    assert_error("layer a [icon: store]", 2, "`icon` is not an option of `layer`", "`description`");
    assert_error("layer a [added]", 2, "only exists between two versions", "`layers \"…\" [delta]`");
    assert_error("layer a {\n  component b [icon: stoer]\n}", 3, "unknown icon", "`icon: store`");
    assert_error("layer a [highlight] {\n  component b [highlight]\n}", 3, "line 2 is already highlighted", "keep");
    assert_error("layer a [description: \"漢\"]", 2, "no `漢`", "");
    let error = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap_err();
    assert!(error("layers \"T\" [links: curved]\nlayer a").message.contains("`links` is not an option of `layers`"));
    assert!(error("architecture \"T\"\nlayer a").help.unwrap().contains("`layers`"));
    assert!(grid("layers \"T\"\nlayer a", &Options::default()).unwrap_err().message.contains("no grid"));
}

#[test]
fn a_component_without_its_icon_is_a_warning() {
    let warnings = |body: &str| compiled(&format!("layers \"T\"\n{body}")).warnings;
    let mixed = warnings("layer a {\n  component b [icon: store]\n  component c\n}\nlayer d { component e }");
    assert_eq!(mixed.len(), 1);
    assert_eq!(mixed[0].span.map(|span| span.line), Some(4));
    assert!(mixed[0].message.contains("`c` has no icon"));
    assert!(warnings("layer a { component b [icon: store]  component c [icon: file] }").is_empty());
}

/// Where a text is written.
fn position(svg: &str, content: &str) -> (f64, f64) {
    let line = svg.lines().find(|line| line.ends_with(&format!(">{content}</text>")));
    let line = line.unwrap_or_else(|| panic!("`{content}` is not drawn"));
    let value = |name: &str| line.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap();
    (value("x").parse().unwrap(), value("y").parse().unwrap())
}

fn example(name: &str) -> String {
    compiled(&std::fs::read_to_string(format!("examples/{name}.trame")).unwrap()).svg
}

/// The places given by the reference drawings.
#[test]
fn the_examples_follow_their_reference() {
    let platform = example("application-platform");
    assert!(platform.contains("viewBox=\"0 0 1400 816\""));
    for (content, at) in [
        ("Applications", (168.0, 200.0)),
        ("Shared services", (168.0, 332.0)),
        ("Infrastructure", (168.0, 716.0)),
        ("Web shop", (428.0, 222.0)),
        ("Notifications", (876.0, 350.0)),
        ("Service mesh", (918.0, 478.0)),
        ("Observability", (1240.0, 192.0)),
        ("Logs", (1240.0, 418.0)),
    ] {
        assert_eq!(position(&platform, content), at, "{content}");
    }
    let model = example("network-model");
    assert!(model.contains("viewBox=\"0 0 1200 848\""));
    for (content, at) in [
        ("7", (92.0, 190.0)),
        ("1", (92.0, 769.0)),
        ("Application", (136.0, 171.0)),
        ("Transmits bits as physical signals", (136.0, 774.0)),
        ("DNS", (757.0, 183.0)),
        ("X.235", (994.0, 375.0)),
        ("UDP", (836.0, 471.0)),
    ] {
        assert_eq!(position(&model, content), at, "{content}");
    }
}

#[test]
fn layers_with_as_many_components_share_their_columns() {
    let svg = svg("layer a { component a-one  component a-two  component a-three }\nlayer b\n\
         layer c { component c-one  component c-two  component c-three }");
    for column in ["one", "two", "three"] {
        assert_eq!(position(&svg, &format!("A {column}")).0, position(&svg, &format!("C {column}")).0);
    }
}

/// The height of the layers says nothing about what stands beside them.
#[test]
fn the_components_beside_the_layers_stay_under_their_title() {
    let places = |layers: usize| {
        let layers: String = (0..layers).map(|layer| format!("layer l{layer}\n")).collect();
        let svg = svg(&format!("{layers}across watch {{ component logs  component traces }}"));
        ["Watch", "Logs", "Traces"].map(|name| position(&svg, name).1)
    };
    assert_eq!(places(4), places(12));
}

/// Two layers with other numbers of components have other places for them, which a line would turn into columns.
#[test]
fn nothing_is_drawn_between_the_components() {
    let strokes = |components: &str| svg(&format!("layer a {{ {components} }}")).matches("stroke=").count();
    assert_eq!(strokes("component b"), strokes("component b  component c  component d"));
}

/// How many components each row of a single layer has.
fn rows(count: usize) -> Vec<usize> {
    let components: String = (0..count).map(|index| format!("  component c{index}\n")).collect();
    let svg = svg(&format!("layer a {{\n{components}}}"));
    let mut rows: BTreeMap<u64, usize> = BTreeMap::new();
    for index in 0..count {
        *rows.entry(position(&svg, &format!("C{index}")).1 as u64).or_default() += 1;
    }
    rows.into_values().collect()
}

#[test]
fn many_components_take_rows_of_close_lengths() {
    assert_eq!(rows(2), [2]);
    assert_eq!(rows(6), [6]);
    assert_eq!(rows(8), [4, 4]);
    for count in 1..=30 {
        let rows = rows(count);
        assert_eq!(rows.iter().sum::<usize>(), count);
        assert!(rows.iter().all(|&length| length <= 6), "{count}: {rows:?}");
        assert!(rows.windows(2).all(|pair| pair[0] >= pair[1]), "the longest ones come first: {rows:?}");
        assert!(rows[0] - rows[rows.len() - 1] <= 1, "{count}: {rows:?}");
    }
}

#[test]
fn numbers_go_up_from_the_lowest_layer() {
    let numbered = |options: &str, body: &str| {
        let svg = drawn(&format!("layers \"T\" [{options}]\n{body}")).unwrap();
        let numbers = svg.lines().filter(|line| line.contains("font-size=\"38\"")).skip(1);
        numbers.map(|line| line.split(['>', '<']).nth(2).unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(numbered("numbered", "layer a { component b }\nacross c\nlayer d\nlayer e"), ["3", "2", "1"]);
    assert_eq!(numbered("delta, numbered", "layer a\nlayer b [removed]\nlayer c [added]"), ["2", "1"]);
    let error = compile("layers \"T\" [delta, numbered]\nlayer a [removed]", Path::new("."), &Options::default());
    assert!(error.unwrap_err().message.contains("no layer to number"));
}

#[test]
fn a_highlight_is_a_single_accent() {
    let accents = |body: &str| svg(body).matches("fill=\"#244EDD\"").count();
    let body = "layer a {\n  component b\n  component c\n}\nlayer d\nacross e";
    assert_eq!(accents(body), 0);
    for (line, highlighted) in [
        ("layer a", "layer a [highlight]"),
        ("component c", "component c [highlight]"),
        ("layer d", "layer d [highlight]"),
        ("across e", "across e [highlight]"),
    ] {
        assert_eq!(accents(&body.replace(line, highlighted)), 1, "{highlighted}");
    }
}

#[test]
fn a_new_version_is_compared_with_the_old_one() {
    let source = |body: &str| format!("layers \"T\"\n{body}");
    let merged = |before: &str, after: &str| {
        let difference = diff(&source(before), &source(after)).unwrap()?;
        assert!(difference.warnings.is_empty(), "{:?}", difference.warnings);
        drawn(&difference.source).unwrap_or_else(|problem| panic!("{problem}"));
        let lines = difference.source.lines().skip(1).map(str::trim).filter(|line| !line.is_empty());
        Some(lines.collect::<Vec<_>>().join("\n"))
    };
    let old = "layer a { component x  component y }\nlayer b [description: \"v1\"]\nlayer c { component z }";
    assert_eq!(merged(old, old), None);
    assert_eq!(merged(old, &old.replace("x  component y", "y  component x")), None, "a row has no order of its own");
    let new = "layer a { component x  component z }\nlayer b [description: \"v2\"] { component w }\nacross d";
    let expected = "layer a {\ncomponent x\ncomponent y [removed]\n\
        component z [changed, description: \"moved from C\"]\n}\n\
        layer b [changed, description: \"v1 to v2\"] {\ncomponent w [added]\n}\nlayer c [removed] {\n}\nacross d [added]";
    assert_eq!(merged(old, new).unwrap(), expected);
}

#[test]
fn the_order_of_the_layers_is_a_change() {
    let layers = |names: &str| {
        let lines: String = names.chars().map(|name| format!("layer {name}\n")).collect();
        format!("layers \"T\"\n{lines}across side\n")
    };
    let changes = |old: &str, new: &str| -> Vec<String> {
        let source = diff(&layers(old), &layers(new)).unwrap().map(|difference| difference.source).unwrap_or_default();
        source.lines().filter(|line| line.contains("changed")).map(str::to_owned).collect()
    };
    assert!(changes("abcd", "abcd").is_empty());
    assert_eq!(changes("abcd", "bcda"), ["layer a [changed, description: \"was above B\"]"]);
    assert_eq!(changes("abcd", "dabc"), ["layer d [changed, description: \"was the lowest\"]"]);
    assert!(changes("abcd", "abxcd").is_empty(), "a new layer moves none of the others");
}

const NAMES: [&str; 9] = [
    "API",
    "Web shop",
    "Identity provider",
    "Object storage and archives",
    "Notifications",
    "OS",
    "PostgreSQL",
    "Fraud detection, scoring and manual review of the suspicious orders",
    "10GBASE-SR",
];
const DESCRIPTIONS: [&str; 4] = [
    "one word",
    "Delivers data between processes",
    "What the customers see, on the web, on their phone and in the shops, whatever their country",
    "v2",
];
const LONG_WORD: &str = "Internationalisation-and-localisation-of-everything";

/// The names of what a layer holds, after its own.
struct Written {
    names: Vec<String>,
    is_across: bool,
}

/// Every name ends with a number of its own, so that it can be found in the drawing.
fn random_stack(seed: u64) -> (String, Vec<Written>) {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let is_delta = random.below(4) == 0;
    let mut count = 0;
    let mut has_highlight = false;
    let mut name = |random: &mut Random| {
        count += 1;
        let words = if random.below(40) == 0 { LONG_WORD } else { random.pick(&NAMES) };
        format!("{words} n{count}")
    };
    let mut options = |random: &mut Random, icon: Option<&str>, change: Option<&str>| {
        let mut options: Vec<String> = icon.iter().map(|icon| format!("icon: {icon}")).collect();
        options.extend(change.map(str::to_owned));
        if random.below(4) == 0 {
            options.push(format!("description: \"{}\"", random.pick(&DESCRIPTIONS)));
        }
        if !has_highlight && random.below(12) == 0 {
            has_highlight = true;
            options.push("highlight".to_owned());
        }
        if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) }
    };
    let mut header = Vec::new();
    for (option, odds) in [("numbered", 3), ("theme: dark", 3), ("subtitle: \"From the top to the lowest one\"", 4)] {
        if random.below(odds) == 0 {
            header.push(option);
        }
    }
    header.extend(is_delta.then_some("delta"));
    let header = if header.is_empty() { String::new() } else { format!(" [{}]", header.join(", ")) };
    let mut source = format!("layers \"Random {seed}\"{header}\n");
    if is_delta {
        source.push_str("layer first [added]\n");
    }
    let mut written = Vec::new();
    let layers = 1 + random.below(8);
    let across = random.below(3);
    for index in 0..layers + across {
        let is_across = index >= layers;
        let title = name(random);
        let change = |random: &mut Random| {
            if is_delta { random.pick(&[None, None, Some("added"), Some("removed"), Some("changed")]) } else { None }
        };
        let own = change(random);
        let word = if is_across { "across" } else { "layer" };
        let _ = write!(source, "{word} l{index} \"{title}\"{}", options(random, None, own));
        let mut names = vec![title];
        let components = random.pick(&[0, 1, 2, 3, 3, 4, 5, 8, if is_across { 6 } else { 19 }]);
        let has_icons = random.below(3) > 0;
        source.push_str(if components > 0 { " {\n" } else { "\n" });
        for component in 0..components {
            let title = name(random);
            let icon =
                (has_icons && random.below(12) > 0).then(|| random.pick(&["store", "shop", "aws/lambda", "trace"]));
            let change = match own {
                Some("removed") => own,
                Some("added") => Some("added"),
                _ => change(random),
            };
            let _ = writeln!(source, "  component l{index}c{component} \"{title}\"{}", options(random, icon, change));
            names.push(title);
        }
        source.push_str(if components > 0 { "}\n" } else { "" });
        written.push(Written { names, is_across });
    }
    (source, written)
}

/// The lines that end with the number of each name.
fn endings(svg: &str, names: &[String]) -> Vec<Text> {
    let (_, texts) = texts(svg);
    let is_ending = |text: &Text| {
        let last = text.content.rsplit(' ').next().unwrap_or_default();
        names.iter().any(|name| name.rsplit(' ').next() == Some(last))
    };
    let found: Vec<Text> = texts.into_iter().filter(is_ending).collect();
    assert_eq!(found.len(), names.len(), "each name is drawn once");
    found
}

fn check(seed: u64) -> Result<(), String> {
    let (source, written) = random_stack(seed);
    let svg = drawn(&source)?;
    let wrong = |message: &str| Err(format!("{message}\n{source}"));
    if svg != drawn(&source)? {
        return wrong("the same source gives another drawing");
    }
    // A layer shows its icons when each of its components has one.
    let layers = source.split("\nlayer ").flat_map(|part| part.split("\nacross "));
    let icons = |layer: &str| (layer.matches("icon: ").count(), layer.matches("  component ").count());
    let icons: usize =
        layers.map(icons).filter(|(icons, components)| icons == components).map(|(icons, _)| icons).sum();
    if svg.matches("scale(1.33)").count() + svg.matches("<svg x=").count() != icons {
        return wrong("an icon is missing");
    }
    let mut bottom = 0.0;
    let mut right = 0.0_f32;
    let (across, layers): (Vec<&Written>, Vec<&Written>) = written.iter().partition(|layer| layer.is_across);
    for layer in layers {
        let texts = endings(&svg, &layer.names);
        if texts.iter().any(|text| text.area.top() < bottom) {
            return wrong(&format!("`{}` is not under the layer above it", layer.names[0]));
        }
        bottom = texts.iter().map(|text| text.area.bottom()).fold(bottom, f32::max);
        right = texts.iter().map(|text| text.area.right()).fold(right, f32::max);
        // The components are read from the left to the right, on the right of the name.
        if texts[1..].iter().any(|text| text.area.left() < texts[0].area.right()) {
            return wrong(&format!("a component of `{}` is under its name", layer.names[0]));
        }
    }
    for layer in across {
        let texts = endings(&svg, &layer.names);
        if texts.iter().any(|text| text.area.left() < right) {
            return wrong(&format!("`{}` is not beside the others", layer.names[0]));
        }
        if texts.windows(2).any(|pair| pair[0].area.bottom() > pair[1].area.top()) {
            return wrong(&format!("the components of `{}` are not one under the other", layer.names[0]));
        }
        right = texts.iter().map(|text| text.area.right()).fold(right, f32::max);
    }
    Ok(())
}

/// The seeds are shared between several tests so that they run side by side.
fn check_seeds(seeds: std::ops::Range<u64>) {
    let failures: Vec<String> = seeds.filter_map(|seed| check(seed).err()).collect();
    assert!(failures.is_empty(), "{} stacks failed\n{}", failures.len(), failures.join("\n"));
}

macro_rules! seeds {
    ($($name:ident: $seeds:expr),* $(,)?) => {
        $(#[test] fn $name() { check_seeds($seeds); })*
    };
}

seeds! {
    random_stacks_0: 0..50,
    random_stacks_1: 50..100,
    random_stacks_2: 100..150,
    random_stacks_3: 150..200,
}
