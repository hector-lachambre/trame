//! Mind maps: the mistakes of the author, both sides of the subject, and branches that never cross.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
use trame::{Diagnostic, Options, compile, diff, grid};

const ACCENT: &str = "#244EDD";
const INK: &str = "#15253B";
/// Widest page, unless the texts cannot be cut.
const PAGE: f64 = 1584.0;

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

#[track_caller]
fn assert_error(body: &str, line: usize, message: &str, help: &str) {
    let error = error(&format!("mindmap \"T\"\n{body}"));
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[track_caller]
fn svg(source: &str) -> String {
    drawn(source).unwrap_or_else(|problem| panic!("{problem}"))
}

#[test]
fn an_idea_has_a_name_and_a_text() {
    assert_error("idea", 2, "expected the name of the element", "");
    assert_error("idea a \"\"", 2, "the title of `a` is empty", "remove the text");
    assert_error("idea a {\n  idea b \"  \"\n}", 3, "the title of `b` is empty", "");
    assert_error("idea a {\n}", 2, "`a` holds nothing", "remove the braces");
    assert_error("idea a {\n  idea b", 2, "never closed", "add a `}`");
    assert_error("idea a { idea cost }\nidea b { idea cost }", 3, "`cost` is declared twice", "its own name");
    assert!(error("mindmap \"T\"").message.contains("no element"));
    assert!(error("mindmap").message.contains("title"));
}

#[test]
fn the_braces_say_what_other_kinds_write() {
    assert_error("idea a\nidea b\na -> b", 4, "no links", "`idea a { idea b }`");
    assert_error("group a {\n  idea b\n}", 2, "not a statement", "is an `idea` too");
    assert_error("idea a {\n  node b\n}", 3, "not a statement of `mindmap`", "use `idea`");
    assert_error("idea a\ngrid {\n  a\n}", 3, "not a statement", "the order of the source decides");
    assert_error("idea a [icon: file]", 2, "`icon` is not an option", "`description`, `highlight`");
    assert_error("idea a [highlight] {\n  idea b [highlight]\n}", 3, "line 2 is already highlighted", "");
    assert!(error("mindmap \"T\" [direction: right]\nidea a").message.contains("not an option of `mindmap`"));
    assert!(grid("mindmap \"T\"\nidea a", &Options::default()).unwrap_err().message.contains("no grid"));
}

#[test]
fn a_mind_map_has_no_second_version() {
    let sources = ["mindmap \"T\"\nidea a", "mindmap \"T\"\nidea a\nidea b"];
    assert!(diff(sources[0], sources[1]).is_err());
    assert!(error("mindmap \"T\" [delta]\nidea a").message.contains("`delta` is not an option"));
}

#[test]
fn what_is_written_is_drawn() {
    let svg = svg("mindmap \"Team seminar\" [subtitle: \"Two days in June\"]
        idea place [description: \"Less than an hour away\"] { idea rooms \"Rooms & meals\" }
        idea programme { idea workshop [highlight, description: \"One topic\"]  idea walk }");
    let written = [
        "Team seminar",
        "Two days in June",
        "Place",
        "Less than an hour away",
        "Rooms & meals",
        "Programme",
        "Workshop",
        "One topic",
        "Walk",
    ];
    let mut found: Vec<String> = texts(&svg).1.into_iter().map(|text| text.content).collect();
    found.sort();
    let mut expected = written.map(str::to_owned);
    expected.sort();
    assert_eq!(found, expected);
    let line = |text: &str| svg.lines().find(|line| line.contains(&format!(">{text}<"))).unwrap().to_owned();
    assert!(line("Workshop").contains(ACCENT) && line("Walk").contains(INK) && !line("One topic").contains(ACCENT));
}

#[test]
fn the_subject_stands_out_when_no_idea_does() {
    let fill = |source: &str| {
        let svg = svg(source);
        svg.lines().find(|line| line.starts_with("<ellipse")).unwrap().rsplit('"').nth(1).unwrap().to_owned()
    };
    assert_eq!(fill("mindmap \"T\"\nidea a"), ACCENT);
    assert_eq!(fill("mindmap \"T\"\nidea a [highlight]"), INK);
    assert_eq!(fill("mindmap \"T\"\nidea a { idea b { idea c [highlight] } }"), INK);
}

#[test]
fn a_mind_map_needs_no_lock() {
    let compiled = compile("mindmap \"T\"\nidea a", Path::new("."), &Options::default()).unwrap();
    assert!(compiled.lock.is_none() && compiled.warnings.is_empty());
}

type Point = (f64, f64);

/// The branch of an idea, read again from the drawing.
#[derive(Debug, Clone)]
struct Branch {
    /// The middle of its line, from the idea that it comes from.
    line: Vec<Point>,
    /// Where its level part starts.
    from: f64,
}

impl Branch {
    fn start(&self) -> Point {
        self.line[0]
    }

    fn end(&self) -> Point {
        self.line[self.line.len() - 1]
    }
}

fn number(element: &str, name: &str) -> f64 {
    let (_, rest) = element.split_once(&format!(" {name}=\"")).unwrap_or_else(|| panic!("no {name} in {element}"));
    rest.split('"').next().unwrap().parse().unwrap()
}

fn cubic([a, b, c, d]: [Point; 4]) -> Vec<Point> {
    const CHORDS: i32 = 24;
    let at = |step: i32| {
        let t = f64::from(step) / f64::from(CHORDS);
        let u = 1.0 - t;
        let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let sum = |points: [f64; 4]| points.iter().zip(weights).map(|(value, weight)| value * weight).sum();
        (sum([a.0, b.0, c.0, d.0]), sum([a.1, b.1, c.1, d.1]))
    };
    (0..=CHORDS).map(at).collect()
}

fn branch(data: &str) -> Branch {
    let spaced: String = data.chars().map(|c| if c.is_ascii_alphabetic() { ' ' } else { c }).collect();
    let v: Vec<f64> = spaced.split_whitespace().map(|value| value.parse().unwrap()).collect();
    let middle = |a: f64, b: f64| f64::midpoint(a, b);
    let (curve, end) = match v[..] {
        // A main branch is an outline: down one edge, around the tip, and back along the other.
        [x, top, out, _, bend, _, from, above, to, _, _, _, _, _, _, _, _, _, below, turn, _, back, _, _, bottom] => {
            let (start, level) = (middle(top, bottom), middle(above, below));
            ([(x, start), (middle(out, back), start), (middle(bend, turn), level), (from, level)], to)
        }
        [x, y, a, b, c, d, from, level, to] => ([(x, y), (a, b), (c, d), (from, level)], to),
        // The branch goes straight on. Only the ones that are not highlighted say where the text starts.
        [x, y, to] => return Branch { line: vec![(x, y), (to, y)], from: x },
        [x, y, a, b, c, d, from, level] => {
            return Branch { line: cubic([(x, y), (a, b), (c, d), (from, level)]), from };
        }
        _ => panic!("an unknown path: {data}"),
    };
    let mut line = cubic(curve);
    line.push((end, curve[3].1));
    Branch { line, from: curve[3].0 }
}

/// The branches in the order of the source.
fn branches(svg: &str) -> Vec<Branch> {
    let mut branches: Vec<Branch> = Vec::new();
    for line in svg.lines().filter(|line| line.starts_with("<path")) {
        let data = line.split('"').nth(1).unwrap();
        let is_outline = data.ends_with('Z');
        if line.contains(ACCENT) || line.contains("#99B6FF") {
            // Drawn over the level part of the last one, or after it.
            if !is_outline {
                let run = branch(data);
                branches.last_mut().unwrap().line.push(run.end());
            }
        } else {
            branches.push(branch(data));
        }
    }
    branches
}

fn center(svg: &str) -> Point {
    let ellipse = svg.lines().find(|line| line.starts_with("<ellipse")).unwrap();
    (number(ellipse, "cx"), number(ellipse, "cy"))
}

fn cross(a: (Point, Point), b: (Point, Point)) -> bool {
    let side = |(p, q): (Point, Point), r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let is_split = |line, (p, q): (Point, Point)| {
        let (first, second) = (side(line, p), side(line, q));
        first.abs() > 1.0 && second.abs() > 1.0 && first.signum() != second.signum()
    };
    is_split(a, b) && is_split(b, a)
}

struct Shape {
    source: String,
    holders: Vec<Option<usize>>,
}

impl Shape {
    fn children(&self, id: usize) -> Vec<usize> {
        (0..self.holders.len()).filter(|&child| self.holders[child] == Some(id)).collect()
    }

    fn mains(&self) -> Vec<usize> {
        (0..self.holders.len()).filter(|&id| self.holders[id].is_none()).collect()
    }
}

/// Up to 60 ideas, on one branch or on many, with texts of every length.
fn random_map(seed: u64, options: &str) -> Shape {
    const NAMES: [&str; 8] = [
        "",
        " ok",
        " Budget",
        " Rooms and meals",
        " Travel (by train, by bus or together)",
        " A first list of everything that has to be ready",
        " Telecommunications/infrastructure-2027",
        " l'été, ñandú & <b>",
    ];
    const DESCRIPTIONS: [&str; 6] = ["", "", "", "Before June", "Agreed with every team, then written down", "gjpqy|"];
    const SUBJECTS: [&str; 5] = [
        "Seminar",
        "Launch of a mobile application",
        "A",
        "Everything that a small association has to prepare before it opens a shared workshop",
        "Antidisestablishmentarianism/2027",
    ];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 11);
    let most = random.pick(&[60, 12, 24]);
    let count = 1 + random.below(most);
    // From a chain to a list of main ideas.
    let spread = 1 + random.below(8);
    let mut holders: Vec<Option<usize>> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for id in 0..count {
        let climb = if random.below(8) < spread { random.below(open.len() + 1) } else { 0 };
        open.truncate((open.len() - climb).min(7));
        holders.push(open.last().copied());
        open.push(id);
    }
    let subtitle = random.pick(&["", "", ", subtitle: \"Two days in June, for the whole team\""]);
    let subject = random.pick(&SUBJECTS);
    let options = format!("{options}{subtitle}");
    let options = options.trim_start_matches(", ");
    let options = if options.is_empty() { String::new() } else { format!(" [{options}]") };
    let mut source = format!("mindmap \"{subject}\"{options}\n");
    let highlighted = random.below(2 * count);
    let mut depths: Vec<usize> = Vec::new();
    for id in 0..count {
        let depth = holders[id].map_or(0, |holder| depths[holder] + 1);
        let previous = depths.last().copied().unwrap_or(0);
        source.push_str(&"}\n".repeat(previous.saturating_sub(depth)));
        let mut options = Vec::new();
        let description = random.pick(&DESCRIPTIONS);
        if !description.is_empty() {
            options.push(format!("description: \"{description}\""));
        }
        options.extend((id == highlighted).then(|| "highlight".to_owned()));
        let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
        let block = if holders.get(id + 1) == Some(&Some(id)) { " {" } else { "" };
        let _ = writeln!(source, "idea e{id} \"E{id}{}\"{options}{block}", random.pick(&NAMES));
        depths.push(depth);
    }
    source.push_str(&"}\n".repeat(depths[count - 1]));
    Shape { source, holders }
}

/// Checks a drawing read again from its file: each idea is on its branch, in its place, and no branch crosses another.
fn check_branches(shape: &Shape, svg: &str) {
    let source = &shape.source;
    let branches = branches(svg);
    let (middle, _) = center(svg);
    assert_eq!(branches.len(), shape.holders.len(), "{source}");
    let is_left = |id: usize| branches[id].end().0 < middle;

    for (id, holder) in shape.holders.iter().enumerate() {
        let Branch { from, .. } = branches[id];
        let (to, level) = branches[id].end();
        assert_eq!(to < from, is_left(id), "E{id} goes back\n{source}");
        if let Some(holder) = *holder {
            assert_eq!(branches[id].start(), branches[holder].end(), "E{id} does not come from E{holder}\n{source}");
            assert_eq!(is_left(id), is_left(holder), "E{id} is on the other side\n{source}");
        }
        // Its name is just over its run, between both ends.
        let is_name = |line: &&str| {
            line.starts_with("<text")
                && line
                    .split_once(&format!(">E{id}"))
                    .is_some_and(|(_, rest)| !rest.starts_with(|c: char| c.is_ascii_digit()))
        };
        let names: Vec<&str> = svg.lines().filter(is_name).collect();
        assert_eq!(names.len(), 1, "E{id} is drawn once\n{source}");
        let (x, y) = (number(names[0], "x"), number(names[0], "y"));
        let near = 240.0;
        assert!(from.min(to) < x && x < from.max(to), "E{id} is not over its branch\n{source}");
        assert!(y < level - 10.0 && y > level - near, "E{id} is not over its branch\n{source}");

        let children = shape.children(id);
        let levels: Vec<f64> = children.iter().map(|&child| branches[child].end().1).collect();
        assert!(levels.windows(2).all(|pair| pair[0] < pair[1]), "the order changes in E{id}\n{source}");
        if let [first, .., last] = levels[..] {
            assert!((level - f64::midpoint(first, last)).abs() <= 1.0, "E{id} is not centred\n{source}");
        }
        assert!(levels.len() != 1 || (levels[0] - level).abs() <= 1.0, "E{id} does not go straight on\n{source}");
    }

    // The left side from top to bottom, then the right one.
    let mains = shape.mains();
    let on_the_left = mains.iter().take_while(|&&id| is_left(id)).count();
    let (left, right) = mains.split_at(on_the_left);
    assert!(!right.iter().any(|&id| is_left(id)), "the sides are mixed\n{source}");
    assert_eq!(left.is_empty(), mains.len() == 1, "a side is empty\n{source}");
    for side in [left, right] {
        assert!(side.windows(2).all(|pair| branches[pair[0]].end().1 < branches[pair[1]].end().1), "{source}");
    }

    for (id, branch) in branches.iter().enumerate() {
        for (other, against) in branches[..id].iter().enumerate() {
            let crosses =
                (branch.line.windows(2)).any(|a| against.line.windows(2).any(|b| cross((a[0], a[1]), (b[0], b[1]))));
            assert!(!crosses, "E{id} crosses E{other}\n{source}");
        }
    }
}

macro_rules! random_maps {
    ($($name:ident: $options:expr, $seeds:expr),* $(,)?) => { $(
        #[test]
        fn $name() {
            let mut ideas = 0;
            for seed in $seeds {
                let shape = random_map(seed, $options);
                check_branches(&shape, &svg(&shape.source));
                ideas += shape.holders.len();
            }
            assert!(ideas > 400, "the maps are large enough to mean something");
        }
    )* };
}

random_maps! {
    random_maps: "", 0..60,
    more_random_maps: "", 60..120,
    random_maps_in_the_dark: "theme: dark", 120..160,
}

fn list(count: usize, prefix: &str) -> String {
    (0..count).fold(String::new(), |mut list, index| {
        let _ = writeln!(list, "idea {prefix}{index} \"Idea {prefix}{index}\"");
        list
    })
}

/// How many of the main branches go to the left, and the size of the page.
fn page(body: &str) -> (usize, f64, f64) {
    let svg = svg(&format!("mindmap \"Subject\"\n{body}"));
    let middle = center(&svg).0;
    let left = branches(&svg).into_iter().filter(|branch| branch.start().0 < middle && branch.end().0 < middle);
    let mains = left.filter(|branch| (branch.start().0 - middle).abs() < 96.0).count();
    (mains, number(&svg, "width"), number(&svg, "height"))
}

#[test]
fn both_sides_have_the_same_height() {
    assert_eq!(page(&list(2, "a")).0, 1);
    assert_eq!(page(&list(60, "a")).0, 30);
    // A large branch is as high as several small ones, and it stays whole.
    let large = format!("idea large {{\n{}}}\n", list(8, "b"));
    assert_eq!(page(&format!("{large}{}", list(4, "a"))).0, 1);
    assert_eq!(page(&format!("{}{large}", list(4, "a"))).0, 4);
    assert_eq!(page(&format!("idea alone\nidea large {{\n{}}}", list(25, "b"))).0, 1);
}

#[test]
fn a_single_branch_goes_straight_on() {
    let svg = svg("mindmap \"Subject\"\nidea a { idea b { idea c { idea d { idea e { idea f } } } } }");
    let (_, y) = center(&svg);
    let branches = branches(&svg);
    assert!(branches.iter().all(|branch| branch.line.iter().all(|point| (point.1 - y).abs() < 0.01)), "{branches:?}");
    assert!(branches.windows(2).all(|pair| pair[0].end() == pair[1].start()));
}

#[test]
fn a_page_is_as_wide_as_its_texts_allow() {
    let long = "A very long sentence about what has to be ready before the first day of the seminar";
    let deep = |name: &str| {
        format!(
            "idea {name}a \"{long}\" {{ idea {name}b \"{long}\" {{ idea {name}c \"{long}\" {{ idea {name}d }} }} }}\n"
        )
    };
    let (_, width, _) = page(&format!("{}{}", deep("x"), deep("y")));
    assert!(width <= PAGE, "the lines are shorter instead: {width}");
    let (_, width, height) = page("idea a");
    assert!(width < 700.0 && height < 220.0, "a small map has a small page: {width} x {height}");
}

/// The page of the art direction, that a change of rule must not move.
#[test]
fn the_reference_keeps_its_layout() {
    let source = std::fs::read_to_string("examples/product-launch.trame").unwrap();
    let svg = svg(&source);
    assert_eq!((number(&svg, "width"), number(&svg, "height"), center(&svg)), (1584.0, 764.0, (792.0, 394.0)));
    let starts = branches(&svg).into_iter().filter(|branch| (branch.start().0 - 792.0).abs() == 128.0);
    let runs: Vec<[f64; 3]> = starts.map(|branch| [branch.from, branch.end().0, branch.end().1]).collect();
    let expected = [
        [504.0, 408.0, 230.0],
        [464.0, 312.0, 496.0],
        [456.0, 312.0, 660.0],
        [1096.0, 1192.0, 166.0],
        [1136.0, 1240.0, 394.0],
        [1104.0, 1208.0, 622.0],
    ];
    assert_eq!(runs, expected);
}

#[test]
fn a_thousand_ideas_are_drawn() {
    let held = format!("idea a {{\n{}}}\nidea b", list(1000, "l"));
    for body in [list(1000, "l"), held] {
        let source = format!("mindmap \"T\"\n{body}");
        let svg = compile(&source, Path::new("."), &Options::default()).unwrap().svg;
        assert!(svg.contains(">Idea l999<"));
    }
}
