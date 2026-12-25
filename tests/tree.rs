//! Trees: the mistakes of the author, how a page is composed, and drawings where everything is aligned.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
use trame::{Diagnostic, Options, compile, grid};

const ACCENT: &str = "#244EDD";

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

#[track_caller]
fn assert_error(body: &str, line: usize, message: &str, help: &str) {
    let error = error(&format!("tree \"T\"\n{body}"));
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[track_caller]
fn svg(source: &str) -> String {
    drawn(source).unwrap_or_else(|problem| panic!("{problem}"))
}

#[test]
fn a_tree_has_one_root() {
    assert_error("node a\nnode b", 3, "one root, and `a` already is", "`b` between the braces of `a`");
    assert_error("node a {\n  node b\n}\nnode c", 5, "one root", "in an element above them");
    assert!(error("tree \"T\"").message.contains("no element"));
    svg("tree \"T\"\nnode a");
}

#[test]
fn an_element_holds_something_that_has_a_text() {
    assert_error("node a {\n}", 2, "`a` holds nothing", "remove the braces");
    assert_error("node a {\n  node b \"\"\n}", 3, "the title of `b` is empty", "remove the text");
    assert_error("node a \"  \"", 2, "the title of `a` is empty", "");
    assert_error("node a {\n  node b", 2, "never closed", "add a `}`");
    assert_error("node a {\n  node b {\n    node a\n  }\n}", 4, "`a` is declared twice", "its own name");
}

#[test]
fn the_braces_say_what_other_kinds_write() {
    assert_error("node a {\n  node b\n}\na -> b", 5, "no links", "`node a { node b }`");
    assert_error("group a {\n  node b\n}", 2, "not a statement", "is a `node` too");
    assert_error("node a {\n  service b\n}", 3, "not a statement of `tree`", "use `node`");
    assert_error("node a\ngrid {\n  a\n}", 3, "not a statement", "the braces decide");
    assert_error("node a [parent: b]", 2, "`parent` is not an option", "`description`, `icon`, `highlight`");
    assert_error("node a [highlight] {\n  node b [highlight]\n}", 3, "line 2 is already highlighted", "");
    assert!(grid("tree \"T\"\nnode a", &Options::default()).unwrap_err().message.contains("no grid"));
    // Elsewhere, an element still holds nothing.
    let error = error("architecture \"T\"\nservice a {\n  service b\n}");
    assert!(error.message.contains("cannot hold anything"), "{error:?}");
}

#[test]
fn a_direction_is_down_or_right() {
    for (header, message, help) in [
        ("tree \"T\" [direction: left]", "`direction` cannot be `left`", "`down`, `right`"),
        ("tree \"T\" [direction]", "has no value", "direction: down"),
        ("architecture \"T\" [direction: down]", "not an option of `architecture`", ""),
    ] {
        let error = error(&format!("{header}\nnode a"));
        assert_eq!(error.span.map(|span| span.line), Some(1), "{error:?}");
        assert!(error.message.contains(message), "{error:?}");
        assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
    }
}

#[test]
fn a_tree_needs_no_lock() {
    let compiled = compile("tree \"T\"\nnode a {\n  node b\n}", Path::new("."), &Options::default()).unwrap();
    assert!(compiled.lock.is_none() && compiled.warnings.is_empty());
}

#[test]
fn what_is_written_is_drawn() {
    let svg = svg("tree \"Shop\" [subtitle: \"Its parts\", legend-highlight: \"In progress\"]
        node shop \"Web shop\" [description: \"Since 2019\", icon: browser] {
          node cart [icon: package]
          node pay \"Payment\" [description: \"Cards & transfers\", highlight]
        }");
    let written = ["Shop", "Its parts", "Web shop", "Since 2019", "Cart", "Payment", "Cards & transfers"];
    let found: Vec<String> = texts(&svg).1.into_iter().map(|text| text.content).collect();
    assert!(written.iter().all(|text| found.iter().any(|found| found == text)), "{found:?}");
    assert!(found.iter().any(|text| text == "In progress"), "{found:?}");
    assert_eq!(svg.matches("<use").count() + svg.matches("<g ").count(), 2, "one icon for each element that has one");
    // A leaf has no box: its name takes the accent.
    let name = svg.lines().find(|line| line.contains(">Payment<")).unwrap();
    assert!(name.contains(ACCENT), "{name}");
}

/// Where an element is: the box around it, or nothing for a leaf, then the first line of its name.
#[derive(Debug, Clone, Copy)]
struct Place {
    area: Option<[f64; 4]>,
    at: (f64, f64),
    /// Whether its text is centred there.
    is_centred: bool,
}

impl Place {
    fn area(self) -> [f64; 4] {
        self.area.expect("this element holds others")
    }

    fn middle(self) -> (f64, f64) {
        let [x, y, width, height] = self.area();
        (x + width / 2.0, y + height / 2.0)
    }
}

fn number(element: &str, name: &str) -> f64 {
    let (_, rest) = element.split_once(&format!(" {name}=\"")).unwrap_or_else(|| panic!("no {name} in {element}"));
    rest.split('"').next().unwrap().parse().unwrap()
}

/// The elements of a drawing, whose names start with `E0`, `E1` and so on.
fn places(svg: &str, count: usize) -> Vec<Place> {
    let mut places = vec![None; count];
    let mut area = None;
    for line in svg.lines() {
        // The sign of a change can be a small rectangle.
        if line.starts_with("<rect x=") && line.contains(" rx=") && number(line, "width") > 100.0 {
            area = Some(["x", "y", "width", "height"].map(|name| number(line, name)));
        } else if let Some((_, text)) = line.split_once(">E").filter(|_| line.starts_with("<text")) {
            let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
            let Ok(element) = digits.parse::<usize>() else { continue };
            let (at, is_centred) = ((number(line, "x"), number(line, "y")), line.contains("text-anchor=\"middle\""));
            let previous = places[element].replace(Place { area: area.take(), at, is_centred });
            assert!(previous.is_none(), "E{element} is drawn twice");
        }
    }
    places.into_iter().enumerate().map(|(id, place)| place.unwrap_or_else(|| panic!("E{id} is not drawn"))).collect()
}

/// The points where the pieces of the links start, turn and end.
fn link_points(svg: &str) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for path in svg.lines().filter(|line| line.starts_with("<path") && line.contains("fill=\"none\"")) {
        let data = path.split('"').nth(1).unwrap();
        // The signs of the changes are drawn with other commands.
        if data.contains(|c: char| c.is_ascii_alphabetic() && !"MLA".contains(c)) {
            continue;
        }
        for command in data.split(['M', 'L', 'A']).filter(|command| !command.is_empty()) {
            let values: Vec<f64> = command.split_whitespace().map(|value| value.parse().unwrap()).collect();
            points.push((values[values.len() - 2], values[values.len() - 1]));
        }
    }
    points
}

struct Shape {
    source: String,
    holders: Vec<Option<usize>>,
}

impl Shape {
    fn children(&self, id: usize) -> Vec<usize> {
        (0..self.holders.len()).filter(|&child| self.holders[child] == Some(id)).collect()
    }

    fn depth(&self, id: usize) -> usize {
        self.holders[id].map_or(0, |holder| 1 + self.depth(holder))
    }

    fn is_leaf(&self, id: usize) -> bool {
        id > 0 && self.children(id).is_empty()
    }
}

/// A tree of up to 40 elements, deep or wide, with texts of every length.
fn random_tree(seed: u64, header: &str, is_delta: bool) -> Shape {
    const NAMES: [&str; 8] = [
        "",
        " ok",
        " Payments",
        " Data platform",
        " Warehouse management",
        " Coordination of the studies in northern countries",
        " Telecommunications infrastructure",
        " d'été, ñandú & <b>",
    ];
    const DESCRIPTIONS: [&str; 8] = [
        "",
        "",
        "2,400 kB",
        "−4.5%",
        "Site reliability engineer",
        "24/7",
        "Three sites, two languages and one protocol for all",
        "IT",
    ];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 1 + random.below(if seed.is_multiple_of(3) { 40 } else { 16 });
    // From a chain to a flat list.
    let spread = 1 + random.below(8);
    let mut holders: Vec<Option<usize>> = vec![None];
    let mut open = vec![0];
    for id in 1..count {
        // The parent is the last element or one above it, so that the ids follow the source.
        let climb = if random.below(8) < spread { random.below(open.len()) } else { 0 };
        open.truncate(open.len() - climb);
        // A chain of forty would be a drawing that nobody asks for.
        open.truncate(9);
        holders.push(open.last().copied());
        open.push(id);
    }
    let mut changes: Vec<&str> = Vec::new();
    for holder in &holders {
        let change = match holder.map(|holder| changes[holder]) {
            _ if !is_delta => "",
            Some("removed") => "removed",
            Some("added") => random.pick(&["added", "added", "changed", ""]),
            None => "changed",
            _ => random.pick(&["added", "removed", "changed", "", "", ""]),
        };
        changes.push(change);
    }
    let mut source = format!("tree \"Random {seed}\"{header}\n");
    let highlighted = random.below(2 * count);
    let mut depths: Vec<usize> = Vec::new();
    for id in 0..count {
        let depth = holders[id].map_or(0, |holder| depths[holder] + 1);
        if let Some(&previous) = depths.last() {
            (depth..previous).rev().for_each(|level| {
                let _ = writeln!(source, "{}}}", "  ".repeat(level));
            });
        }
        let mut options = Vec::new();
        let description = random.pick(&DESCRIPTIONS);
        if !description.is_empty() {
            options.push(format!("description: \"{description}\""));
        }
        if random.below(5) == 0 {
            options.push(format!("icon: {}", random.pick(&["file", "aws/lambda", "clock"])));
        }
        options.extend((id == highlighted).then(|| "highlight".to_owned()));
        options.extend(Some(changes[id]).filter(|change| !change.is_empty()).map(str::to_owned));
        let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
        let block = if holders.get(id + 1) == Some(&Some(id)) { " {" } else { "" };
        let _ = writeln!(source, "{}node e{id} \"E{id}{}\"{options}{block}", "  ".repeat(depth), random.pick(&NAMES));
        depths.push(depth);
    }
    (0..depths[count - 1]).rev().for_each(|level| {
        let _ = writeln!(source, "{}}}", "  ".repeat(level));
    });
    Shape { source, holders }
}

/// Checks a drawing read again from its file. `along` gives the coordinate that grows with the levels, `across` the one
/// that the siblings share out.
fn check_alignments(shape: &Shape, svg: &str, is_downward: bool) {
    let source = &shape.source;
    let count = shape.holders.len();
    let places = places(svg, count);
    let points = link_points(svg);
    let (along, across) = if is_downward { (1, 0) } else { (0, 1) };
    let axis = |id: usize| <[f64; 2]>::from(places[id].middle())[across];
    let touches = |id: usize, level: f64| {
        points.iter().any(|&point| {
            let point = <[f64; 2]>::from(point);
            (point[along] - level).abs() < 0.1 && (point[across] - axis(id)).abs() < 0.1
        })
    };
    let boxes: Vec<usize> = (0..count).filter(|&id| !shape.is_leaf(id)).collect();
    for &id in &boxes {
        let area = places[id].area();
        let children = shape.children(id);
        let (first, last) = (area[along], area[along] + area[along + 2]);
        // The boxes of a level share their two sides.
        for &other in boxes.iter().filter(|&&other| other > id) {
            let theirs = places[other].area();
            if shape.depth(other) == shape.depth(id) {
                assert_eq!((theirs[along], theirs[along + 2]), (first, last - first), "E{id}, E{other}\n{source}");
            }
            let is_apart = |side: usize| {
                area[side] + area[side + 2] <= theirs[side] || theirs[side] + theirs[side + 2] <= area[side]
            };
            assert!(is_apart(0) || is_apart(1), "E{id} covers E{other}\n{source}");
        }
        if id > 0 {
            assert!(touches(id, first - 1.0), "no link reaches E{id}\n{source}");
        }
        // A list can hang from the side of its box.
        if !children.is_empty() && !is_downward {
            assert!(touches(id, last + 1.0), "no link leaves E{id}\n{source}");
        }
        for pair in children.windows(2) {
            let order =
                |id: usize| <[f64; 2]>::from(places[id].area.map_or(places[id].at, |_| places[id].middle()))[across];
            let is_in_a_list = is_downward && children.iter().any(|&child| shape.is_leaf(child));
            assert!(is_in_a_list || order(pair[0]) < order(pair[1]), "the order changes in E{id}\n{source}");
        }
        // Under a trunk, a leaf would look like one more level.
        if is_downward && children.len() > 1 && children.iter().all(|&child| shape.is_leaf(child)) {
            for &child in &children {
                assert!(!places[child].is_centred, "E{child} is under the trunk of E{id}\n{source}");
            }
        }
        // An element is in the middle of those it holds.
        if let [first, .., last] = children[..]
            && !shape.is_leaf(first)
            && !shape.is_leaf(last)
        {
            assert!((axis(id) - (axis(first) + axis(last)) / 2.0).abs() <= 0.5, "E{id} is not centred\n{source}");
        }
    }
    for id in (0..count).filter(|&id| shape.is_leaf(id)) {
        assert!(places[id].area.is_none(), "the leaf E{id} has a box\n{source}");
        if !is_downward {
            // The leaves of a level share their left side, and a link stops just before it.
            let (x, y) = places[id].at;
            for other in (0..count).filter(|&other| shape.is_leaf(other) && shape.depth(other) == shape.depth(id)) {
                assert_eq!(places[other].at.0, x, "E{id}, E{other}\n{source}");
            }
            let reaches = |point: &(f64, f64)| [16.0, 52.0].contains(&(x - point.0)) && (point.1 - y).abs() < 160.0;
            assert!(points.iter().any(reaches), "no link reaches the leaf E{id}\n{source}");
        }
    }
}

macro_rules! random_trees {
    ($($name:ident: $header:expr, $is_downward:expr, $seeds:expr),* $(,)?) => { $(
        #[test]
        fn $name() {
            let mut elements = 0;
            for seed in $seeds {
                let shape = random_tree(seed, $header, $header.contains("delta"));
                check_alignments(&shape, &svg(&shape.source), $is_downward);
                elements += shape.holders.len();
            }
            assert!(elements > 300, "the trees are large enough to mean something");
        }
    )* };
}

random_trees! {
    random_trees_go_down: " [direction: down]", true, 0..60,
    random_trees_go_right: " [direction: right]", false, 60..120,
    random_trees_go_down_in_the_dark: " [direction: down, theme: dark]", true, 120..150,
    random_changes_go_down: " [direction: down, delta]", true, 150..190,
    random_changes_go_right: " [direction: right, delta]", false, 190..230,
}

#[test]
fn the_compiler_chooses_the_direction() {
    for seed in 300..350 {
        let shape = random_tree(seed, "", false);
        svg(&shape.source);
    }
    // Every way to draw is compared again: the result is the same.
    let source = random_tree(300, "", false).source;
    assert_eq!(svg(&source), svg(&source));
    let is_downward = |body: &str| {
        let places = places(&svg(&format!("tree \"T\"\n{body}")), 3);
        places[0].middle().0 == places[1].middle().0
    };
    assert!(is_downward("node a \"E0\" {\nnode b \"E1\" {\nnode c \"E2\"\n}\n}"));
    let pair = |name: &str, held: &str| format!("node {name}a {{\n{held}}}\nnode {name}b \"Leaf\"\n");
    let deep = format!(
        "node a \"E0\" {{\nnode b \"E1\" {{\nnode c \"E2\"\n}}\n{}}}",
        pair("x", &pair("y", &pair("z", "node last\n")))
    );
    assert!(!is_downward(&deep), "five levels read better from left to right");
}

fn leaves(count: usize) -> String {
    (0..count).fold(String::new(), |mut leaves, index| {
        let _ = writeln!(leaves, "node l{index} \"Leaf {index}\" [description: \"Something to read\"]");
        leaves
    })
}

#[track_caller]
fn assert_page(body: &str, widest: f64) {
    let svg = svg(&format!("tree \"T\"\n{body}"));
    let (width, height) = (number(&svg, "width"), number(&svg, "height"));
    assert!(width <= widest, "{width} x {height}");
    assert!((0.9..=2.4).contains(&(width / height)), "{width} x {height}");
}

#[test]
fn a_wide_tree_is_not_a_strip() {
    for count in [8, 15, 24, 40] {
        assert_page(&format!("node root {{\n{}}}", leaves(count)), 1680.0);
    }
    // Many leaves beside a branch, then a leaf beside a branch of fifteen.
    assert_page(&format!("node root {{\nnode branch {{\nnode only\n}}\n{}}}", leaves(12)), 1680.0);
    assert_page(&format!("node root {{\nnode alone\nnode branch {{\n{}}}\n}}", leaves(15)), 1680.0);
}

/// The ways to draw it are compared one at a time: together, they would take gigabytes.
#[test]
fn a_thousand_leaves_are_drawn() {
    for branch in ["", "node branch {\nnode only\n}\n"] {
        let source = format!("tree \"T\"\nnode root {{\n{branch}{}}}", leaves(1000));
        let svg = compile(&source, Path::new("."), &Options::default()).unwrap().svg;
        assert!(svg.contains(">Leaf 999<"));
    }
}

/// Leaves that share a trunk beside a branch would seem to belong to an element that is not there.
#[test]
fn a_leaf_beside_a_branch_has_its_own_link() {
    let source = "tree \"T\" [direction: down]\nnode a \"E0\" {\nnode b \"E1\"\nnode c \"E2\"\nnode d \"E3\" {\nnode e \"E4\"\n}\n}";
    let svg = svg(source);
    let places = places(&svg, 5);
    let points = link_points(&svg);
    for leaf in [1, 2] {
        let (x, y) = places[leaf].at;
        assert_eq!(y, places[1].at.1);
        assert!(points.iter().any(|point| point.0 == x && point.1 < y), "{points:?}");
    }
}

#[test]
fn quantities_share_a_column() {
    let body = |second: &str| {
        format!(
            "tree \"T\" [direction: right]\nnode a {{\nnode b \"Images\" [description: \"1,520 kB\"]\nnode c \"Code\" [description: \"{second}\"]\n}}"
        )
    };
    let end = |svg: &str, text: &str| {
        let line = svg.lines().find(|line| line.contains(&format!(">{text}<"))).unwrap().to_owned();
        (number(&line, "x"), number(&line, "y"), line.contains("\"end\""))
    };
    let quantities = svg(&body("64 kB"));
    let (first, second) = (end(&quantities, "1,520 kB"), end(&quantities, "64 kB"));
    assert!(first.2 && second.2 && first.0 == second.0, "{first:?} {second:?}");
    assert_eq!(first.1, end(&quantities, "Images").1, "on the line of its name");
    // A sentence stays under the name.
    let sentence = svg(&body("scripts and styles"));
    assert_eq!(end(&sentence, "scripts and styles").0, end(&sentence, "Code").0);
    assert!(end(&sentence, "scripts and styles").1 > end(&sentence, "Code").1);
}

#[test]
fn a_change_follows_the_branches() {
    let source = |body: &str| format!("tree \"T\" [delta]\nnode a {{\n{body}\n}}");
    let error = |body: &str| error(&source(body));
    let kept = error("node b [removed] {\nnode c\n}");
    assert!(kept.message.contains("`c` stays in `b`, which is removed"), "{kept:?}");
    assert_eq!(kept.span.map(|span| span.line), Some(4));
    let lost = error("node b [added] {\nnode c [removed]\n}");
    assert!(lost.message.contains("`c` is removed from `b`, which is added"), "{lost:?}");
    assert!(error("node b").message.contains("nothing changes"));
    // A link has the colour of what it leads to, and the rest of the tree is quiet.
    let svg = svg(&source("node b\nnode c [added]\nnode d [removed]\nnode e"));
    let colors = svg.lines().filter(|line| line.starts_with("<path") && line.contains("stroke-width=\"2."));
    let mut colors: Vec<&str> =
        colors.map(|line| line.split("stroke=\"").nth(1).unwrap().split('"').next().unwrap()).collect();
    colors.sort_unstable();
    colors.dedup();
    assert!(colors.len() >= 3, "{colors:?}");
}
