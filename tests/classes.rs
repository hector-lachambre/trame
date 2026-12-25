//! Class diagrams: what is written is what is drawn, one trunk for the children of a class, every parent above its
//! children, and a diamond on the side of the whole.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
use trame::{Options, compile};

const TRIANGLE: &str = "M0 0L-20 -11L-20 11Z";
const DIAMOND: &str = "M0 0L-14 -9L-28 0L-14 9Z";
const ARROW: &str = "M-15 -8L0 0L-15 8";

fn svg(source: &str) -> String {
    drawn(source).unwrap_or_else(|problem| panic!("{problem}"))
}

fn contents(svg: &str) -> Vec<String> {
    texts(svg).1.into_iter().map(|text| text.content).collect()
}

#[track_caller]
fn assert_error(source: &str, line: usize, message: &str, help: &str) {
    let source = format!("classes \"T\"\n{source}");
    let error = compile(&source, Path::new("."), &Options::default()).map(|_| ()).unwrap_err();
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn center(self) -> f64 {
        self.x + self.width / 2.0
    }

    fn holds(self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    fn overlaps(self, other: Area) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

fn attribute(tag: &str, name: &str) -> Option<f64> {
    let value = tag.split(&format!(" {name}=\"")).nth(1)?.split('"').next()?;
    value.parse().ok()
}

/// The outline of each class, by name.
fn boxes(svg: &str) -> BTreeMap<String, Area> {
    let areas = svg.split("<rect").skip(1).filter(|tag| attribute(tag, "rx") == Some(16.0)).filter_map(|tag| {
        let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| attribute(tag, name));
        Some(Area { x: x?, y: y?, width: width?, height: height? })
    });
    let areas: Vec<Area> = areas.collect();
    let texts = texts(svg).1;
    let name = |area: &Area| {
        let inside = texts.iter().filter(|text| area.holds(f64::from(text.area.left()), f64::from(text.area.top())));
        let mut inside = inside.filter(|text| !text.content.starts_with('«')).collect::<Vec<_>>();
        inside.sort_by(|a, b| a.area.top().total_cmp(&b.area.top()));
        inside[0].content.clone()
    };
    areas.iter().map(|area| (name(area), *area)).collect()
}

/// Where each symbol of a shape has its tip, and whether it is filled with the colour of the links.
fn symbols(svg: &str, shape: &str) -> Vec<(f64, f64, bool)> {
    let tags = svg.split("<path").skip(1).filter(|tag| tag.starts_with(&format!(" d=\"{shape}\"")));
    let place = |tag: &str| {
        let mut at = tag.split("translate(").nth(1).unwrap().split(')').next().unwrap().split(' ');
        let mut next = || at.next().unwrap().parse::<f64>().unwrap();
        let color = |name: &str| tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap();
        (next(), next(), color("fill") == color("stroke"))
    };
    tags.map(place).collect()
}

/// How far a point is from the border of a class.
fn distance(area: Area, (x, y, _): (f64, f64, bool)) -> f64 {
    let away = |value: f64, start: f64, size: f64| (start - value).max(value - start - size).max(0.0);
    away(x, area.x, area.width).hypot(away(y, area.y, area.height))
}

/// The corners of each line that joins classes. The trunk of several ones is drawn in pieces.
fn lines(svg: &str) -> Vec<Vec<(f64, f64)>> {
    let ink = svg.split("<path").find(|tag| tag.contains("transform=") && tag.contains("stroke-width=\"2.75\""));
    let Some(ink) = ink.and_then(|tag| tag.split(" stroke=\"").nth(1)?.split('"').next()) else { return Vec::new() };
    let is_line =
        |tag: &&str| tag.contains(&format!(" stroke=\"{ink}\" stroke-width=\"2.75\"")) && !tag.contains("transform=");
    let corners = |tag: &str| {
        let data = tag.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
        let point = |step: &str| {
            let numbers: Vec<f64> = step.split([' ', ',']).filter_map(|number| number.parse().ok()).collect();
            (numbers[numbers.len() - 2], numbers[numbers.len() - 1])
        };
        data.split(['M', 'L', 'A']).filter(|step| !step.is_empty()).map(point).collect()
    };
    svg.split("<path").skip(1).filter(is_line).map(corners).collect()
}

/// Whether a line stops at `point` for a reason: a class, with the symbol in between, or another piece of its trunk.
fn arrives(point: (f64, f64), own: usize, lines: &[Vec<(f64, f64)>], boxes: &BTreeMap<String, Area>) -> bool {
    let (x, y) = point;
    let crosses = |pair: &[(f64, f64)]| {
        let within = |value: f64, a: f64, b: f64| (a.min(b) - 0.5..=a.max(b) + 0.5).contains(&value);
        within(x, pair[0].0, pair[1].0) && within(y, pair[0].1, pair[1].1)
    };
    let mut others = lines.iter().enumerate().filter(|(index, _)| *index != own);
    boxes.values().any(|area| distance(*area, (x, y, false)) < 34.0)
        || others.any(|(_, line)| line.windows(2).any(crosses))
}

const SHAPES: &str = "class Shape [abstract] {\n  # origin: Point\n  + area(): Float [abstract]\n}\n";

#[test]
fn members_are_drawn_as_they_are_written() {
    let source = "classes \"T\"\nclass orderLine_2 {\n  - id: UUID\n  ~ tags: Map<String, List<Tag>>\n  count\n  \
                  + add(line: Line, quantity: Integer): Order\n  clear()\n  + find(id)\n}\n";
    let contents = contents(&svg(source));
    let expected = [
        "orderLine_2",
        "\u{2212}",
        "id:",
        "UUID",
        "~",
        "tags:",
        "Map<String, List<Tag>>",
        "count",
        "+",
        "add(line: Line, quantity: Integer):",
        "Order",
        "clear()",
        "find(id)",
    ];
    for text in expected {
        assert!(contents.iter().any(|content| content == text), "`{text}` is not in {contents:?}");
    }
}

#[test]
fn a_header_says_what_it_is() {
    let svg = svg("classes \"T\"\ninterface Shape\nenumeration Color {\n  red\n  darkBlue\n}\nclass Ink [abstract]\n");
    let contents = contents(&svg);
    for text in ["«interface»", "«enumeration»", "Shape", "Color", "red", "darkBlue", "Ink"] {
        assert!(contents.iter().any(|content| content == text), "`{text}` is not in {contents:?}");
    }
    // Only the name of the abstract class leans.
    let leaning = svg.split("<text").filter(|tag| tag.contains("font-style=\"italic\"")).collect::<Vec<_>>();
    assert_eq!(leaning.len(), 1, "{leaning:?}");
    assert!(leaning[0].contains(">Ink<"));
}

#[test]
fn a_number_sign_starts_a_member_or_a_comment() {
    let source = "classes \"T\" # a comment\n# kept: Out\nclass A { # another one\n  # origin: Point\n  # name # a comment\n  \
                  # area(): Float [abstract] # a comment\n  # a comment of words\n  ## title\n  #tight\n  - b: C # last: one\n} # end\n";
    let contents = contents(&svg(&source.replace("class A", "class A [abstract]")));
    let expected = ["T", "A", "#", "origin:", "Point", "#", "name", "#", "area():", "Float", "\u{2212}", "b:", "C"];
    assert_eq!(contents.iter().map(String::as_str).collect::<BTreeSet<_>>(), BTreeSet::from(expected));
    assert_eq!(contents.iter().filter(|content| *content == "#").count(), 3, "{contents:?}");
}

#[test]
fn children_share_one_trunk_and_one_triangle() {
    let names = ["Circle", "Square", "Ellipse", "Polygon"];
    let children: String = names.iter().map(|name| format!("class {name} [extends: Shape]\n")).collect();
    let svg = svg(&format!("classes \"T\"\n{SHAPES}{children}"));
    let triangles = symbols(&svg, TRIANGLE);
    assert_eq!(triangles.len(), 1);
    let boxes = boxes(&svg);
    let shape = boxes["Shape"];
    assert_eq!((triangles[0].0, triangles[0].1), (shape.center(), shape.y + shape.height + 2.0));
    // In the order of the source, on one line, with the parent in the middle.
    let children = names.map(|name| boxes[name]);
    assert!(children.windows(2).all(|pair| pair[1].x == pair[0].x + pair[0].width + 32.0 && pair[1].y == pair[0].y));
    assert_eq!(children[0].center() + children[3].center(), 2.0 * shape.center());
    assert_eq!(children[0].y, shape.y + shape.height + 128.0);
}

#[test]
fn inheritance_and_implementation_have_their_own_trunk() {
    let source = "classes \"T\"\ninterface Port\ninterface Wide [extends: Port]\ninterface Long [extends: Port]\n\
                  class A [implements: Port]\nclass B [implements: Port]\n";
    let svg = svg(source);
    assert_eq!(symbols(&svg, TRIANGLE).len(), 2);
    assert!(svg.contains("stroke-dasharray"));
}

#[test]
fn many_children_take_several_rows_on_one_trunk() {
    let children: String = (0..12).map(|child| format!("class C{child} [extends: Shape]\n")).collect();
    let svg = svg(&format!("classes \"T\"\n{SHAPES}{children}"));
    assert_eq!(symbols(&svg, TRIANGLE).len(), 1);
    let boxes = boxes(&svg);
    let rows: BTreeSet<i64> = (0..12).map(|child| boxes[&format!("C{child}")].y as i64).collect();
    assert!(rows.len() > 1 && rows.len() < 5, "{rows:?}");
}

#[test]
fn the_diamond_is_on_the_side_of_the_whole() {
    for (option, is_filled) in [("composition", true), ("aggregation", false)] {
        let svg = svg(&format!("classes \"T\"\nclass Order\nclass Line\nOrder 1 -- 0..* Line \"lines\" [{option}]\n"));
        let diamonds = symbols(&svg, DIAMOND);
        assert_eq!(diamonds.len(), 1);
        assert_eq!(diamonds[0].2, is_filled);
        let boxes = boxes(&svg);
        assert!(distance(boxes["Order"], diamonds[0]) < 3.0 && distance(boxes["Line"], diamonds[0]) > 60.0);
    }
}

#[test]
fn each_end_keeps_its_own_texts() {
    let svg = svg("classes \"T\"\nclass Order\nclass Line\nOrder 1 -- 2..5 Line \"lines\"\n");
    let boxes = boxes(&svg);
    let texts = texts(&svg).1;
    let nearest = |content: &str| {
        let text = texts.iter().find(|text| text.content == content).expect("the text is drawn");
        let at = (f64::from(text.area.x() + text.area.width() / 2.0), f64::from(text.area.y()), false);
        if distance(boxes["Order"], at) < distance(boxes["Line"], at) { "Order" } else { "Line" }
    };
    assert_eq!([nearest("1"), nearest("2..5"), nearest("lines")], ["Order", "Line", "Line"]);
}

#[test]
fn a_dependency_points_at_what_it_needs() {
    let svg = svg(
        "classes \"T\"\nclass Report\nclass Printer\nclass Paper\nReport ..> Printer \"prints on\"\nPrinter -> Paper\n",
    );
    let arrows = symbols(&svg, ARROW);
    let boxes = boxes(&svg);
    let touches = |name: &str| arrows.iter().filter(|arrow| distance(boxes[name], **arrow) < 3.0).count();
    assert_eq!([touches("Report"), touches("Printer"), touches("Paper")], [0, 1, 1]);
    assert!(contents(&svg).iter().any(|content| content == "prints on"));
}

#[test]
fn an_operation_and_the_one_it_replaces_have_their_types_in_line() {
    let source = "classes \"T\"\ninterface Method {\n  + authorize(amount: Money): Authorization\n  \
                  + refund(payment: Payment): Refund\n}\nclass Card [implements: Method] {\n  \
                  + authorize(amount: Money): Authorization\n}\n";
    let svg = svg(source);
    let boxes = boxes(&svg);
    let texts = texts(&svg).1;
    let types = texts.iter().filter(|text| text.content == "Authorization").map(|text| f64::from(text.area.left()));
    let columns: BTreeSet<i64> = types
        .zip(texts.iter().filter(|text| text.content == "Authorization"))
        .map(|(x, text)| {
            let y = f64::from(text.area.top());
            let own = boxes.values().find(|area| area.holds(x, y)).expect("a type stands in a class");
            (x - own.x).round() as i64
        })
        .collect();
    assert_eq!(columns.len(), 1, "{columns:?}");
}

#[test]
fn long_members_take_several_lines() {
    let source = "classes \"T\"\nclass Calendar {\n  + findAvailableSlots(room: MeetingRoom, from: DateTime, to: DateTime, \
                  attendees: Integer): List<ReservationSlot>\n  - configurationOfTheEngine: AvailabilityEngineConfiguration\n}\n";
    let svg = svg(source);
    assert!(boxes(&svg)["Calendar"].width <= 480.0);
    let written = contents(&svg).concat();
    for word in ["findAvailableSlots", "attendees", "List<ReservationSlot>", "AvailabilityEngineConfiguration"] {
        assert!(written.contains(word), "{written}");
    }
}

#[test]
fn the_reference_drawing_keeps_its_measures() {
    let source = std::fs::read_to_string("examples/geometric-shapes.trame").unwrap();
    let lock = std::fs::read_to_string("examples/geometric-shapes.trame.lock").unwrap();
    let drawing = compile(&source, Path::new("."), &Options { lock: Some(lock), ..Options::default() }).unwrap().svg;
    let boxes = boxes(&drawing);
    let area = |x: f64, y: f64, width: f64, height: f64| Area { x, y, width, height };
    assert_eq!(boxes["Drawing"], area(48.0, 128.0, 352.0, 184.0));
    assert_eq!(boxes["Shape"], area(528.0, 128.0, 320.0, 184.0));
    assert_eq!(boxes["SvgRenderer"], area(976.0, 128.0, 352.0, 184.0));
    assert_eq!(boxes["Circle"], area(48.0, 440.0, 296.0, 152.0));
    assert_eq!(boxes["Polygon"], area(1032.0, 440.0, 296.0, 152.0));
}

#[test]
fn the_lock_gives_the_same_drawing() {
    let source = random_classes(3);
    let first = compile(&source, Path::new("."), &Options::default()).unwrap();
    let again = compile(&source, Path::new("."), &Options { lock: first.lock.clone(), ..Options::default() }).unwrap();
    assert_eq!(first.svg, again.svg);
    assert_eq!(first.svg, compile(&source, Path::new("."), &Options::default()).unwrap().svg);
}

#[test]
fn an_imposed_grid_is_followed() {
    let source = "classes \"T\"\nclass A\nclass B [extends: A]\nclass C [extends: A]\nclass D\nD -- A\n";
    let boxes = boxes(&svg(&format!("{source}grid {{\n  D A .\n  . B C\n}}\n")));
    assert!(boxes["D"].x < boxes["A"].x && boxes["B"].x < boxes["C"].x && boxes["A"].y < boxes["B"].y);
    // Even against the usual order.
    svg(&format!("{source}grid {{\n  B . D\n  C A .\n}}\n"));
}

#[test]
fn mistakes_in_a_member_are_explained() {
    assert_error("class A {\n  - amount Money\n}", 3, "comes after a colon", "`- amount: Money`");
    assert_error("class A {\n  + pay() Money\n}", 3, "comes after a colon", "`+ pay(): Money`");
    assert_error("class A {\n  int id\n}", 3, "comes after a colon", "`id: int`");
    assert_error("class A {\n  +Money total\n}", 3, "comes after a colon", "`+ total: Money`");
    assert_error("class A {\n  - void pay()\n}", 3, "comes after a colon", "`- pay(): void`");
    assert_error("class A {\n  - amount:\n}", 3, "expected a type after this colon", "`- amount: Money`");
    assert_error("class A {\n  + pay(amount: Money\n}", 3, "never closed", "+ capture");
    assert_error("class A {\n  + pay(: Money)\n}", 3, "cannot be read", "(amount: Money");
    assert_error("class A {\n  + : Money\n}", 3, "expected the name of a member", "`- amount: Money`");
    assert_error("class A {\n  - a: B\n  + a: C\n}", 4, "already has an attribute `a`", "");
    assert_error("class A {\n  + a(b: C)\n  + a(b: C): D\n}", 4, "already has an operation `a`", "");
    assert_error("class A {\n  + a() [static]\n}", 3, "`static` is not an option of a member", "abstract");
    assert_error("class A {\n  + a() [abstract]\n}", 3, "`A` is not abstract", "`class A [abstract]`");
    assert_error("class A [abstract] {\n  - a: B [abstract]\n}", 3, "an attribute is never abstract", "`a()`");
    assert_error("enumeration A {\n  one, two\n}", 3, "one value on each line", "comma");
    assert_error("enumeration A {\n  one\n  one\n}", 4, "already has a value `one`", "");
}

#[test]
fn mistakes_in_a_relation_are_explained() {
    let both = "class A\nclass B\ninterface I\nenumeration E {\n  one\n}\n";
    let cases = [
        ("A -- C", "`C` is not declared", ""),
        ("A - B", "this is not a link", "`->`"),
        ("A 1 B", "expected `--`, `->` or `..>`", "--"),
        ("A <-> B", "leads both ways", "`--`"),
        ("A, B -- I", "a relation joins two classes", "one line"),
        ("A 1 ..> B", "a dependency has no `1`", "`--`"),
        ("A ..> B [composition]", "a dependency holds nothing", "`--`"),
        ("A -- B [composition, aggregation]", "already a composition", "keep one"),
        ("A -- B [dashed]", "`dashed` is not an option", "composition"),
        ("A 0..1 -- * A", "joins `A` to itself", "`- parent: A`"),
        ("class C [extends: A, B]", "a class extends a single class", "implements"),
        ("class C [extends: I]", "`I` is an interface", "`[implements: I]`"),
        ("class C [implements: A]", "`A` is a class", "`[extends: A]`"),
        ("class C [extends: E]", "`E` is an enumeration, which has no children", ""),
        ("interface C [extends: A]", "an interface only extends interfaces", "`interface A`"),
        ("class C [implements: I, I]", "`I` is given twice", "keep one"),
        ("class C [extends: D]", "`D` is not declared", ""),
        ("class C [extends: C]", "its own ancestor", ""),
        ("class C [extends]", "`extends`", "extends: "),
    ];
    for (line, message, help) in cases {
        assert_error(&format!("{both}{line}\n"), 8, message, help);
    }
    assert_error(
        "class A [extends: B]\nclass B [extends: C]\nclass C [extends: A]",
        2,
        "is its own ancestor",
        "remove",
    );
    assert_error("group g {\n  class A\n}\nclass B\nB -- g", 6, "`g` is a group", "one of its classes");
}

#[test]
fn mistakes_in_a_statement_are_explained() {
    assert_error("enum A", 2, "`enum` is not a statement", "`enumeration`");
    assert_error("clas A", 2, "`clas` is not a statement", "`class`");
    assert_error("class 2nd", 2, "`2nd`", "");
    assert_error("class A\nclass A", 3, "`A`", "");
    assert_error("class A [abstrac]", 2, "`abstrac` is not an option", "`abstract`");
}

const TYPES: [&str; 7] =
    ["String", "Integer", "Money", "DateTime", "List<OrderLine>", "Map<String, Address>", "Boolean[]"];
const FIELDS: [&str; 7] = ["id", "name", "createdAt", "unitPrice", "deliveryAddress", "status", "numberOfAttempts"];
const ACTIONS: [&str; 6] = ["close", "compute", "findByReference", "isValid", "toString", "applyDiscount"];
const NAMES: [&str; 6] = ["Order", "Customer", "PaymentMethod", "Item", "ShippingAddressValidator", "Log"];

fn random_member(random: &mut Random, index: usize) -> String {
    let sign = random.pick(&["+ ", "- ", "# ", "~ ", ""]);
    let kind = random.pick(&TYPES);
    if random.below(2) == 0 {
        return format!("{sign}{}{index}: {kind}", random.pick(&FIELDS));
    }
    let count = random.below(4);
    let parameters: Vec<String> =
        (0..count).map(|at| format!("{}{at}: {}", random.pick(&FIELDS), random.pick(&TYPES))).collect();
    let returned = if random.below(2) == 0 { format!(": {kind}") } else { String::new() };
    format!("{sign}{}{index}({}){returned}", random.pick(&ACTIONS), parameters.join(", "))
}

/// Classes of every size, with parents, interfaces and relations of every kind. Names end with their number.
fn random_classes(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 11);
    let count = 1 + random.below(11);
    let theme = random.pick(&["light", "dark"]);
    let mut source = format!("classes \"Random {seed}\" [theme: {theme}]\n");
    // The interfaces first, then the classes, each under one that comes before it.
    let interfaces = random.below(count / 3 + 1);
    let names: Vec<String> = (0..count).map(|index| format!("{}{index}", random.pick(&NAMES))).collect();
    let grouped = if random.below(3) == 0 { random.below(count) } else { count };
    for index in 0..count {
        if index == grouped {
            source.push_str("group shared \"Shared library\" {\n");
        }
        let is_interface = index < interfaces;
        let mut options: Vec<String> = Vec::new();
        if index > interfaces && random.below(3) > 0 {
            options.push(format!("extends: {}", names[interfaces + random.below(index - interfaces)]));
        }
        if !is_interface && interfaces > 0 && random.below(3) == 0 {
            options.push(format!("implements: {}", names[random.below(interfaces)]));
        }
        if index == count - 1 && random.below(2) == 0 {
            options.push("highlight".to_owned());
        }
        let word = if is_interface { "interface" } else { "class" };
        let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
        let _ = write!(source, "{word} {}{options}", names[index]);
        let members: Vec<String> = (0..random.below(5)).map(|at| random_member(random, at)).collect();
        if members.is_empty() {
            source.push('\n');
        } else {
            let _ = write!(source, " {{\n  {}\n}}\n", members.join("\n  "));
        }
    }
    if grouped < count {
        source.push_str("}\n");
    }
    let mut joined = BTreeSet::new();
    for _ in 0..random.below(count) {
        let (a, b) = (random.below(count), random.below(count));
        if a == b || !joined.insert((a.min(b), a.max(b))) {
            continue;
        }
        let (a, b) = (&names[a], &names[b]);
        let _ = match random.below(4) {
            0 => writeln!(source, "{a} ..> {b} \"{}\"", random.pick(&["", "uses", "prints on"])),
            1 => writeln!(source, "{a} -> {b}"),
            kind => {
                let option = random.pick(&["", " [composition]", " [aggregation]"]);
                let (from, to) = (random.pick(&["", "1 ", "0..1 "]), random.pick(&["", " 0..*", " 1..*", " 2..12"]));
                let role = if kind == 2 { " \"items\"" } else { "" };
                writeln!(source, "{a} {from}--{to} {b}{role}{option}")
            }
        };
    }
    source
}

/// What any class diagram has to respect, checked on the drawing alone.
fn defects(source: &str) -> Result<(), String> {
    let svg = drawn(source)?;
    let boxes = boxes(&svg);
    let mut defects = Vec::new();
    let mut parents: BTreeSet<(String, bool)> = BTreeSet::new();
    let mut declared = 0;
    for line in source.lines().filter(|line| line.starts_with("class ") || line.starts_with("interface ")) {
        declared += 1;
        let name = line.split_whitespace().nth(1).unwrap();
        let options = line.split(['[', ']']).nth(1).unwrap_or_default();
        for option in options.split(", ") {
            let Some((word, parent)) = option.split_once(": ") else { continue };
            parents.insert((parent.to_owned(), word == "implements"));
            if boxes[parent].y + boxes[parent].height > boxes[name].y {
                defects.push(format!("`{parent}` is not above `{name}`"));
            }
        }
    }
    let triangles = symbols(&svg, TRIANGLE);
    if triangles.len() != parents.len() {
        defects.push(format!("{} triangles for {parents:?}", triangles.len()));
    }
    for (parent, _) in &parents {
        if !triangles.iter().any(|&at| distance(boxes[parent], at) < 3.0) {
            defects.push(format!("no triangle touches `{parent}`"));
        }
    }
    if boxes.len() != declared {
        defects.push(format!("{} classes instead of {declared}", boxes.len()));
    }
    for (name, area) in &boxes {
        let overlapped = boxes.iter().filter(|(other, own)| *other > name && own.overlaps(*area));
        defects.extend(overlapped.map(|(other, _)| format!("`{name}` and `{other}` overlap")));
    }
    let diamonds: usize =
        source.lines().filter(|line| line.contains("composition]") || line.contains("aggregation]")).count();
    if symbols(&svg, DIAMOND).len() != diamonds {
        defects.push(format!("{} diamonds instead of {diamonds}", symbols(&svg, DIAMOND).len()));
    }
    let lines = lines(&svg);
    for (index, line) in lines.iter().enumerate() {
        let ends = [line[0], line[line.len() - 1]];
        let lost = ends.into_iter().filter(|&end| !arrives(end, index, &lines, &boxes));
        defects.extend(lost.map(|(x, y)| format!("a line stops nowhere at {x}, {y}")));
    }
    if defects.is_empty() { Ok(()) } else { Err(format!("{}\n{source}", defects.join("\n"))) }
}

fn check_seeds(seeds: std::ops::Range<u64>) {
    let failures: Vec<String> = seeds.filter_map(|seed| defects(&random_classes(seed)).err()).collect();
    assert!(failures.is_empty(), "{} failures\n{}", failures.len(), failures.join("\n\n"));
}

macro_rules! seeds {
    ($($name:ident: $seeds:expr),* $(,)?) => {
        $(#[test] fn $name() { check_seeds($seeds); })*
    };
}

seeds! {
    random_classes_0: 0..20,
    random_classes_1: 20..40,
    random_classes_2: 40..60,
    random_classes_3: 60..80,
    random_classes_4: 80..100,
    random_classes_5: 100..120,
}
