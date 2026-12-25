//! Quadrants: what their author sees when a place is wrong, and what every drawing guarantees.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
use trame::editor::{Position, complete, occurrences, symbols};
use trame::{Options, compile};

const AXES: &str =
    "axis effort [from: \"Low effort\", to: \"High effort\"]\naxis value [from: \"Low\", to: \"High\"]\n";

fn svg(source: &str) -> String {
    let compiled = compile(source, Path::new("."), &Options::default());
    let compiled = compiled.unwrap_or_else(|error| panic!("{}\n{source}", error.render("t.trame", source)));
    assert!(compiled.lock.is_none(), "nothing is searched, so there is nothing to keep");
    compiled.svg
}

/// The axes are on the lines 2 and 3, and the mistake on a later one.
#[track_caller]
fn assert_error(lines: &str, line: usize, message: &str, help: &str) {
    assert_source_error(&format!("quadrant \"T\"\n{AXES}{lines}"), line, message, help);
}

#[track_caller]
fn assert_source_error(source: &str, line: usize, message: &str, help: &str) {
    let error = compile(source, Path::new("."), &Options::default()).expect_err(source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn an_item_has_a_number_on_both_axes() {
    assert_error("item a [effort: 30]", 4, "`a` has no place on the axis `value`", "`value: 50`");
    assert_error("item a", 4, "`a` has no place on the axis `effort`", "from 0 to 100");
    assert_error("item a [effort: 30, value: 101]", 4, "`value` goes from 0 to 100", "50 its middle");
    assert_error("item a [effort: 30, value: high]", 4, "the value of `value` is a number", "`[value: 50]`");
    assert_error("item a [effort: 30, value: \"8\"]", 4, "the value of `value` is a number", "`[value: 50]`");
    assert_error("item a [effort: 30, value: nan]", 4, "the value of `value` is a number", "`[value: 50]`");
    assert_error("item a [effort: 1.2.3, value: 4]", 4, "the value of `effort` is a number", "`[effort: 50]`");
    assert_error("item a [effort: -5, value: 4]", 4, "a number has no sign", "never negative");
    assert_error("item a [efort: 5, value: 4]", 4, "`efort` is not an option of `item`", "`effort`");
    assert_error("item a [cost: 5, value: 4]", 4, "`cost` is not an option", "`highlight`, `effort`, `value`");
    assert_error("item a [effort: 5, effort: 4]", 4, "`effort` is given twice", "keep one");
}

#[test]
fn a_quadrant_has_two_axes() {
    assert_source_error("quadrant \"T\"\nitem a [effort: 5]", 2, "`effort` is not an option", "`axis effort`");
    assert_source_error("quadrant \"T\"", 1, "has two axes", "`axis effort [from:");
    assert_source_error("quadrant \"T\"\naxis effort", 1, "has two axes", "add the second one");
    assert_error("axis risk", 4, "this is another one", "`description`");
    let one_end = "quadrant \"T\"\naxis effort [from: \"Low\"]\naxis value";
    assert_source_error(one_end, 2, "only one of its ends", "`to: \"…\"`");
    let title = "quadrant \"T\"\naxis effort \"Effort\" [from: \"Low\", to: \"High\"]\naxis value";
    assert_source_error(title, 2, "this title is never drawn", "remove the title");
}

#[test]
fn each_quarter_has_one_name() {
    assert_error("quarter plan", 4, "`plan` does not say which quarter it is", "`at: top-left`");
    assert_error("quarter plan [at: top]", 4, "`at` cannot be `top`", "`top-left`, `top-right`");
    let twice = "quarter plan [at: top-left]\nquarter drop [at: top-left]";
    assert_error(twice, 5, "line 4 already names the quarter `top-left`", "keep one");
    let highlights = "quarter plan [at: top-left, highlight]\nitem a [effort: 5, value: 4, highlight]";
    assert_error(highlights, 5, "line 4 is already highlighted", "keep the one");
}

#[test]
fn a_name_is_used_once_and_there_is_nothing_else() {
    assert_error("item a [effort: 1, value: 1]\nitem a [effort: 2, value: 2]", 5, "declared twice", "its own name");
    assert_error("item effort [effort: 1, value: 1]", 4, "declared twice", "its own name");
    assert_error("item a [effort: 1, value: 1]\nitem b [effort: 2, value: 2]\na -> b", 6, "no links", "place");
    assert_error("group a {\n}", 4, "not a statement of `quadrant`", "four quarters");
    assert_error("grid {\n}", 4, "not a statement of `quadrant`", "the numbers");
    assert_error("item a [effort: 1, value: 1, icon: mail]", 4, "`icon` is not an option of `item`", "`description`");
}

/// The frame, then the centre and the radius of each mark, in the order of the source.
fn marks(svg: &str) -> ([f64; 4], Vec<(f64, f64, f64)>) {
    let mut frame = None;
    let mut marks = Vec::new();
    for line in svg.lines().filter(|line| line.starts_with("<rect x=")) {
        let value = |name: &str| -> f64 {
            let start = line.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
            line[start..].split('"').next().unwrap().parse().unwrap()
        };
        let [x, y, width, height, radius] = ["x", "y", "width", "height", "rx"].map(value);
        if line.contains("fill=\"none\"") && radius == 24.0 {
            frame = Some([x, y, width, height]);
        } else if !line.contains("fill=\"none\"") && width == height && (width - 2.0 * radius).abs() < 0.02 {
            marks.push((x + radius, y + radius, radius));
        }
    }
    (frame.expect("a quadrant has a frame"), marks)
}

/// The marks of the example are where the reference drawing has them.
#[test]
fn the_marks_follow_the_reference_drawing() {
    let example = std::fs::read_to_string("examples/quarterly-priorities.trame").unwrap();
    let (frame, marks) = marks(&svg(&example));
    assert_eq!(frame, [184.0, 184.0, 1136.0, 640.0]);
    for (mark, wanted) in [(0, (451.84, 350.4, 7.0)), (3, (526.88, 312.0, 9.0)), (13, (1212.96, 700.8, 7.0))] {
        let (x, y, radius) = marks[mark];
        assert!((x - wanted.0).abs() < 0.02 && (y - wanted.1).abs() < 0.02, "{x} {y}");
        assert_eq!(radius, wanted.2);
    }
}

#[test]
fn what_is_optional_is_optional() {
    let alone = svg("quadrant \"T\"\naxis effort\naxis value \"Business value\"\nitem a [effort: 50, value: 50]");
    let written: Vec<String> = texts(&alone).1.into_iter().map(|text| text.content).collect();
    // An axis without the names of its ends is named at its high end.
    assert_eq!(written, ["T", "Effort", "Business value", "A"]);
    let empty = svg(&format!("quadrant \"T\"\n{AXES}quarter plan [at: top-right]"));
    assert_eq!(texts(&empty).1.len(), 6);
    let before = svg(&format!("quadrant \"T\"\nitem a [effort: 2.5, value: 1]\n{AXES}"));
    assert_eq!(before, svg(&format!("quadrant \"T\"\n{AXES}item a [effort: 2.50, value: 1]")), "in any order");
}

#[test]
fn items_at_the_same_place_share_a_mark() {
    let source = format!(
        "quadrant \"T\"\n{AXES}item a [effort: 30, value: 70]\nitem b [effort: 30, value: 70, description: \"later\"]"
    );
    let svg = svg(&source);
    assert_eq!(marks(&svg).1.len(), 1);
    assert!(["A", "B", "later"].iter().all(|text| svg.contains(&format!(">{text}</text>"))));
}

#[test]
fn a_dense_cluster_has_one_list_with_the_numbers() {
    let mut source = format!("quadrant \"T\"\n{AXES}");
    for item in 0..24 {
        let _ = writeln!(source, "item i{item} [effort: {}, value: {}]", 20 + item % 6, 70 + item / 6);
    }
    let svg = svg(&source);
    assert_eq!(marks(&svg).1.len(), 24);
    let names: Vec<String> =
        texts(&svg).1.into_iter().map(|text| text.content).filter(|text| text.contains('(')).collect();
    assert_eq!(names.len(), 24);
    // From top to bottom, then from left to right.
    assert_eq!([&names[0], &names[23]], ["I18\u{a0}(20,\u{a0}73)", "I5\u{a0}(25,\u{a0}70)"]);
}

/// Items everywhere, in a corner of the plot, or on its axes and its edges.
fn random_quadrant(seed: u64) -> String {
    const WORDS: [&str; 8] =
        ["Search", "Guest-checkout", "Stock-alerts", "Loyalty", "Address-lookup", "Chat", "Returns", "Bulk-orders"];
    const PLACES: [&str; 4] = ["top-left", "top-right", "bottom-left", "bottom-right"];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let mut source = format!("quadrant \"Random {seed}\"\n");
    let end = |random: &mut Random| {
        let long = "What the whole platform team can take in a quarter";
        ["Low", "High effort", long][random.below(3)]
    };
    for axis in ["effort", "value"] {
        let ends = format!(" [from: \"{}\", to: \"{}\"]", end(random), end(random));
        let _ = writeln!(source, "axis {axis}{}", if random.below(4) == 0 { "" } else { &ends });
    }
    let count = 1 + random.below(if seed.is_multiple_of(5) { 40 } else { 16 });
    let highlight = random.below(count + 8);
    for (index, place) in PLACES.iter().enumerate() {
        if random.below(5) > 0 {
            let strong = if highlight == count + index { ", highlight" } else { "" };
            let _ = writeln!(source, "quarter q{index} \"Quarter {index}\" [at: {place}{strong}]");
        }
    }
    let shape = random.below(4);
    let (left, bottom) = (random.below(92), random.below(92));
    for item in 0..count {
        let (effort, value) = match shape {
            0 => (left + random.below(9), bottom + random.below(9)),
            1 => (50 * random.below(3), 25 * random.below(5)),
            _ => (random.below(101), random.below(101)),
        };
        let strong = if highlight == item { ", highlight" } else { "" };
        let more = if random.below(5) == 0 { ", description: \"since the last release\"" } else { "" };
        let word = random.pick(&WORDS);
        let _ = writeln!(source, "item i{item} \"{word}-{item}\" [effort: {effort}, value: {value}{strong}{more}]");
    }
    source
}

/// The numbers of the items in a random source, by name.
fn scores(source: &str) -> Vec<(String, f64, f64)> {
    let items = source.lines().filter(|line| line.starts_with("item"));
    let number = |line: &str, axis: &str| -> f64 {
        let rest = line.split(&format!("{axis}: ")).nth(1).unwrap();
        rest.split([',', ']']).next().unwrap().parse().unwrap()
    };
    items
        .map(|line| (line.split('"').nth(1).unwrap().to_owned(), number(line, "effort"), number(line, "value")))
        .collect()
}

/// In a cluster, a name comes with its numbers.
/// Too long for the room on its line, a name takes two lines beside its mark rather than a place further away.
#[test]
fn a_long_name_stays_close_to_its_mark() {
    let svg = svg(&format!(
        "quadrant \"T\"\n{AXES}item dark \"Dark mode\" [effort: 18, value: 74]\n\
         item search \"Search in the history\" [effort: 35, value: 88]\n\
         item export \"Export to a spreadsheet\" [effort: 22, value: 61]"
    ));
    let (x, y, _) = marks(&svg).1[2];
    let texts = texts(&svg).1;
    let area = texts.iter().find(|text| text.content.starts_with("Export")).unwrap().area;
    let away = |low: f32, high: f32, at: f64| (f64::from(low) - at).max(at - f64::from(high)).max(0.0);
    let distance = away(area.left(), area.right(), x).hypot(away(area.top(), area.bottom(), y));
    assert!(distance < 60.0, "{distance}");
}

/// Close marks keep their size, and names on their sides stay level with them, so that they compare as the marks do.
#[test]
fn close_items_are_seen_as_they_are() {
    for (effort, value) in [(75, 67), (76, 64), (73, 65)] {
        let svg = svg(&format!(
            "quadrant \"T\"\n{AXES}item first [effort: 74, value: 65]\nitem second [effort: {effort}, value: {value}]"
        ));
        let marks = marks(&svg).1;
        // The edge that separates them hides the last pixel.
        assert!(marks.iter().all(|mark| mark.2 >= 7.0), "{marks:?}");
        let texts = texts(&svg).1;
        for (name, mark) in ["First", "Second"].into_iter().zip(&marks) {
            let area = texts.iter().find(|text| text.content == name).unwrap().area;
            let is_beside = f64::from(area.right()) < mark.0 || f64::from(area.left()) > mark.0;
            let offset = f64::from(f32::midpoint(area.top(), area.bottom())) - mark.1;
            assert!(!is_beside || offset.abs() < 3.0, "`{name}` is {offset} away from the height of its mark");
        }
    }
}

fn is_named(text: &str, name: &str) -> bool {
    text.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.trim_start().starts_with('('))
}

fn check(seed: u64) -> Result<(), String> {
    let source = random_quadrant(seed);
    let svg = drawn(&source)?;
    let fail = |what: String| Err(format!("{what}\n{source}"));
    let ([x, y, width, height], marks) = marks(&svg);
    let inset = if source.contains("\nquarter") { 80.0 } else { 32.0 };
    let texts = texts(&svg).1;
    for (name, effort, value) in scores(&source) {
        let at =
            (x + 32.0 + (width - 64.0) * effort / 100.0, y + height - inset - (height - 2.0 * inset) * value / 100.0);
        if !marks.iter().any(|mark| (mark.0 - at.0).abs() < 0.02 && (mark.1 - at.1).abs() < 0.02) {
            return fail(format!("`{name}` has no mark at {at:?}"));
        }
        let written: Vec<_> = texts.iter().filter(|text| is_named(&text.content, &name)).collect();
        let [label] = written.as_slice() else { return fail(format!("`{name}` is written {} times", written.len())) };
        let (left, right) = (f64::from(label.area.left()), f64::from(label.area.right()));
        let (top, bottom) = (f64::from(label.area.top()), f64::from(label.area.bottom()));
        let (middle, center) = (x + width / 2.0, y + height / 2.0);
        let is_across = if effort >= 50.0 { left > middle + 12.0 } else { right < middle - 12.0 };
        let is_up = if value >= 50.0 { bottom < center - 12.0 } else { top > center + 12.0 };
        if !is_across || !is_up || left < x + 12.0 || right > x + width - 12.0 {
            return fail(format!("`{name}` is out of its quarter"));
        }
    }
    Ok(())
}

#[test]
fn random_items_can_all_be_read() {
    let failures: Vec<String> = (0..120).filter_map(|seed| check(seed).err()).collect();
    assert!(failures.is_empty(), "{} failures\n{}", failures.len(), failures.join("\n\n"));
}

#[test]
fn the_same_source_gives_the_same_bytes() {
    let source = random_quadrant(5);
    assert_eq!(svg(&source), svg(&source));
}

#[test]
fn an_editor_knows_the_axes() {
    let source = format!("quadrant \"T\"\n{AXES}item a [effort: 5, ");
    let labels = |source: &str, line: usize, column: usize| -> Vec<String> {
        complete(source, Position { line, column }).1.into_iter().map(|completion| completion.label).collect()
    };
    assert_eq!(labels(&source, 4, 20), ["description", "highlight", "value"]);
    let quarter = format!("quadrant \"T\"\n{AXES}quarter a [at: ");
    assert_eq!(labels(&quarter, 4, 16), ["top-left", "top-right", "bottom-left", "bottom-right"]);

    let found = occurrences(&source, Position { line: 2, column: 7 });
    let places: Vec<_> = found.iter().map(|o| (o.span.line, o.span.column, o.is_declaration)).collect();
    assert_eq!(places, [(2, 6, true), (4, 9, false)]);
    let outline: Vec<String> = symbols(&source).into_iter().map(|symbol| symbol.title).collect();
    assert_eq!(outline, ["effort", "value", "a"]);
}
