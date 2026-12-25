//! Timelines: what their author sees when a date is wrong, and what every drawing guarantees.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn};
use resvg::usvg::{self, FontdbResolver, Group, Node, Resolvers, Tree, fontdb::Database};
use trame::{Options, compile, grid};

fn svg(source: &str) -> String {
    let compiled = compile(source, Path::new("."), &Options::default());
    let compiled = compiled.unwrap_or_else(|error| panic!("{}\n{source}", error.render("t.trame", source)));
    assert!(compiled.lock.is_none(), "nothing is searched, so there is nothing to keep");
    compiled.svg
}

/// The mistake is on the second line of the source, or on a later one.
fn assert_error(lines: &str, line: usize, message: &str, help: &str) {
    let source = format!("timeline \"T\"\n{lines}");
    let error = compile(&source, Path::new("."), &Options::default()).expect_err(&source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn dates_that_do_not_exist_are_refused() {
    assert_error("event 2026-3-5 \"A\"", 2, "is not a date", "`2026-03-15`");
    assert_error("event 14:30:12 \"A\"", 2, "is not a date", "`14:30`");
    assert_error("event 2026-13 \"A\"", 2, "does not exist", "from 01 to 12");
    assert_error("event 2026-02-30 \"A\"", 2, "does not exist", "February 2026 has 28 days");
    assert_error("event 2026-03-15T24:00 \"A\"", 2, "does not exist", "23:59");
    assert_error("event 2026-03T14:30 \"A\"", 2, "a time but no day", "`2026-03-15T14:30`");
    assert_error("event 2026-03-15 14:30 \"A\"", 2, "in one word", "`2026-03-15T14:30`");
    assert_error("period 2026-03 2026-05 \"A\"", 2, "two dates are written in one word", "`period 2026-03..2026-05`");
    assert_error("period 2026-03 -> 2026-05 \"A\"", 2, "no links", "`period 2026-03..2026-05`");
}

#[test]
fn an_entry_has_its_dates_then_its_text() {
    assert_error("event \"A\"", 2, "expected the date", "`event 2026-03-15 \"Launch\"`");
    assert_error("event launch 2026-03-15", 2, "expected the date", "`event 2026-03-15 \"Launch\"`");
    assert_error("event 2026-03-15", 2, "expected what happens", "`event 2026-03-15 \"Launch\"`");
    assert_error("event 2026-03-15 launch", 2, "nothing is expected here", "");
    assert_error("event 2026-01..2026-03 \"A\"", 2, "a single date", "`period`");
    assert_error("period 2026-01 \"A\"", 2, "expected `..`", "2026-01..2026-03");
    assert_error("period 2026-01 to 2026-03 \"A\"", 2, "expected `..`", "2026-01..2026-03");
    assert_error("period 2026-01 - 2026-03 \"A\"", 2, "does not join two dates", "2026-01..2026-03");
    assert_error("period 2026-01.. \"A\"", 2, "expected its last date", "2026-01..2026-03");
}

#[test]
fn a_period_lasts() {
    assert_error("period 2026-08..2026-03 \"A\"", 2, "ends before it starts", "the first date");
    assert_error("period 23:50..00:20 \"A\"", 2, "ends before it starts", "write the day");
    assert_error("period 14:30..14:30 \"A\"", 2, "ends when it starts", "`event`");
    let tight = svg("timeline \"T\"\nperiod 2026-03..2026-03 \"A\"");
    assert_eq!(tight, svg("timeline \"T\"\nperiod 2026-03 .. 2026-03 \"A\""), "spaces around the dots are free");
}

#[test]
fn times_and_days_do_not_mix() {
    assert_error("event 2026-03-15 \"A\"\nevent 14:30 \"B\"", 3, "has no day", "`2026-03-15T14:30`");
    assert_error("event 14:30 \"A\"\nevent 2026-03 \"B\"", 3, "has a day", "`2026-03-15T14:30`");
    assert_error("period 14:30..2026-03 \"A\"", 2, "has a day", "`2026-03-15T14:30`");
    let mixed = "event 2025 \"A\"\nevent 2026-03 \"B\"\nevent 2026-03-15 \"C\"\nevent 2026-03-15T14:30 \"D\"";
    svg(&format!("timeline \"T\"\n{mixed}"));
}

#[test]
fn a_timeline_has_only_dated_entries_and_sections() {
    let entry = "event 2026 \"A\"";
    assert_error(&format!("{entry}\na -> b"), 3, "no links", "dates");
    assert_error(&format!("{entry}\ngrid {{\na\n}}"), 3, "not a statement", "dates");
    assert_error(&format!("group g {{\n{entry}\n}}"), 2, "not a statement", "section");
    assert_error("service a", 2, "not a statement of `timeline`", "`period`");
    assert_error("milestone 2026", 2, "not a statement", "`event`");
    assert_error("section \"S\" {\n}", 2, "is empty", "between its braces");
    assert_error(&format!("section \"S\"\n{entry}"), 2, "between braces", "section \"S\" {");
    assert_error(&format!("section \"S\" {{\n{entry}\n}}\n{entry}"), 5, "outside of it", "of its own");
    assert_error(&format!("section \"漢\" {{\n{entry}\n}}"), 2, "no `漢`", "");
    let error = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap_err();
    assert!(error("timeline \"T\" [links: curved]").message.contains("`links` is not an option of `timeline`"));
    assert!(error("timeline \"T\"").help.unwrap().contains("event 2026-03-15"));
    assert!(grid("timeline \"T\"\nevent 2026 \"A\"", &Options::default()).unwrap_err().message.contains("no grid"));
}

#[test]
fn other_kinds_have_no_periods() {
    let source = "architecture \"T\"\nperiod 2026-01..2026-03 \"A\"";
    let error = compile(source, Path::new("."), &Options::default()).unwrap_err();
    assert!(error.help.unwrap().contains("`timeline`"));
}

/// Left, top, right and bottom of every bar.
fn areas(svg: &str) -> Vec<[f64; 4]> {
    let value = |line: &str, name: &str| -> Option<f64> {
        line.split(&format!(" {name}=\"")).nth(1)?.split('"').next()?.parse().ok()
    };
    let area = |line: &str| {
        let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| value(line, name));
        let (x, y, width, height) = (x?, y?, width?, height?);
        // Nothing else is this thin.
        [10.0, 14.0].contains(&height).then_some([x, y, x + width, y + height])
    };
    svg.lines().filter(|line| line.starts_with("<rect x=")).filter_map(area).collect()
}

fn bars(svg: &str) -> Vec<(f64, f64)> {
    areas(svg).into_iter().map(|[left, _, right, _]| (left, right)).collect()
}

#[test]
fn a_period_includes_its_last_month() {
    let bars = bars(&svg("timeline \"T\"\nperiod 2026-01..2026-03 \"a\"\nperiod 2026-04..2026-04 \"b\"\n\
                          period 2026-04-01..2026-04-30 \"c\"\nperiod 2026-04-01T00:00..2026-05-01T00:00 \"d\""));
    let [a, b, c, d] = bars[..] else { panic!("{bars:?}") };
    assert!((b.0 - a.1 - 4.0).abs() < 0.02, "the first one stops where the second one starts: {bars:?}");
    assert!((b, c) == (c, d), "three ways to write April: {bars:?}");
}

#[test]
fn positions_are_proportional_to_time() {
    let bars = bars(&svg("timeline \"T\"\nperiod 2026-01-01..2026-01-10 \"a\"\nperiod 2026-01-11..2026-01-30 \"b\""));
    let width = |bar: (f64, f64)| bar.1 - bar.0 + 4.0;
    assert!((2.0 * width(bars[0]) - width(bars[1])).abs() < 0.05, "{bars:?}");
}

#[test]
fn an_empty_stretch_is_cut_only_when_the_rest_cannot_be_read() {
    let incident = "event 2026-03-12T10:00 \"a\"\nevent 2026-03-12T10:20 \"b\"\nevent 2026-03-12T10:45 \"c\"";
    assert!(!svg(&format!("timeline \"T\"\n{incident}")).contains(" days<"));
    assert!(svg(&format!("timeline \"T\"\nevent 2026-02-10T10:00 \"before\"\n{incident}")).contains(">over 29 days<"));
    let sparse = svg("timeline \"T\"\nevent 1990 \"a\"\nevent 2020 \"b\"\nevent 2024 \"c\"");
    assert!(!sparse.contains("years<"), "every event can be told apart on the whole scale");
}

#[test]
fn every_period_has_its_text_under_its_bar() {
    let source =
        "timeline \"T\"\nperiod 2026-01..2026-12 \"Long\"\nperiod 2026-02-01..2026-02-03 \"A much longer text\"";
    let svg = svg(source);
    for (title, bar) in ["Long", "A much longer text"].iter().zip(areas(&svg)) {
        let (_, texts) = boxes(&svg);
        let text = texts.iter().find(|(text, _)| text == title).unwrap().1;
        assert!((f64::from(text.left()) - bar[0]).abs() < 4.0 && f64::from(text.top()) > bar[3], "{title}");
    }
}

#[test]
fn a_year_is_not_repeated_after_the_title() {
    let years = |title: &str| {
        let svg = svg(&format!("timeline \"{title}\"\nevent 2026-02 \"a\"\nevent 2026-09 \"b\""));
        svg.matches(">2026<").count()
    };
    assert_eq!((years("Roadmap"), years("Roadmap 2026")), (1, 0));
}

#[test]
fn a_crowd_of_events_puts_its_dates_beside_the_titles() {
    let height = |svg: &str| boxes(svg).0.height();
    let events = |count: usize, minutes: usize| {
        let event = |i: usize| format!("event 14:{:02} \"Storage node {i} down\"\n", minutes * i);
        format!("timeline \"T\"\n{}event 14:40 \"last\"", (0..count).map(event).collect::<String>())
    };
    let baselines = |count: usize, minutes: usize| {
        let svg = svg(&events(count, minutes));
        let baseline = |text: &str| {
            let line = svg.lines().find(|line| line.contains(text)).unwrap();
            line.split(" y=\"").nth(1).unwrap().split('"').next().unwrap().to_owned()
        };
        (baseline(&format!(">14:{minutes:02}<")), baseline(">Storage node 1 down<"))
    };
    let (date, title) = baselines(2, 15);
    assert_ne!(date, title);
    let (date, title) = baselines(9, 2);
    assert_eq!(date, title);
    assert!(height(&svg(&events(9, 2))) < 2.0 * height(&svg(&events(4, 2))));
}

const TITLES: [&str; 7] = [
    "Launch",
    "Architecture review",
    "Decommission the old platform",
    "Error rate back to normal",
    "Beta",
    "Traffic moved to the second region of the cloud provider",
    "Internationalisation",
];
const DESCRIPTIONS: [&str; 5] =
    ["", "", "6 hotels", "decided by the incident lead", "connection pool exhausted, no data lost"];

/// Entries at every precision, over a span that goes from an hour to a century.
fn random_timeline(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let form = random.below(5);
    let span = 2 + random.below(98);
    let date = |random: &mut Random| match form {
        0 => format!("{}", 1920 + random.below(span)),
        1 => format!("{}-{:02}", 2020 + random.below(span) / 12, 1 + random.below(12)),
        2 => format!("2026-{:02}-{:02}", 1 + random.below(span) / 9, 1 + random.below(28)),
        3 => format!("2026-03-{:02}T{:02}:{:02}", 1 + random.below(span) / 9, random.below(24), random.below(60)),
        _ => format!("{:02}:{:02}", 9 + random.below(span) / 9, random.below(60)),
    };
    let is_highlighted = random.below(2) == 0;
    let legend = if is_highlighted { ", legend-highlight: \"Release\"" } else { "" };
    let mut source = format!("timeline \"Random {seed}\" [subtitle: \"Every precision\"{legend}]\n");
    let mut in_section = false;
    for entry in 0..1 + random.below(25) {
        if random.below(7) == 0 {
            let _ = writeln!(source, "{}section \"Part {entry}\" {{", if in_section { "}\n" } else { "" });
            in_section = true;
        }
        let (title, description) = (TITLES[random.below(TITLES.len())], DESCRIPTIONS[random.below(DESCRIPTIONS.len())]);
        let (mut from, mut to) = (date(random), date(random));
        if from > to {
            std::mem::swap(&mut from, &mut to);
        }
        let dates =
            if from == to || random.below(2) == 0 { format!("event {from}") } else { format!("period {from}..{to}") };
        let mut options = Vec::new();
        options.extend((random.below(5) == 0).then(|| "icon: check".to_owned()));
        options.extend((!description.is_empty()).then(|| format!("description: \"{description}\"")));
        options.extend((is_highlighted && entry == 0).then(|| "highlight".to_owned()));
        let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
        let _ = writeln!(source, "{dates} \"{title}\"{options}");
    }
    if in_section {
        source.push_str("}\n");
    }
    source
}

/// What a browser would draw: the box of every text, and of every vertical stroke of the poles.
fn boxes(svg: &str) -> (usvg::Size, Vec<(String, usvg::Rect)>) {
    let fonts = FontdbResolver::new(|| {
        let mut fonts = Database::new();
        for weight in ["Regular", "Medium", "SemiBold"] {
            fonts.load_font_file(format!("assets/fonts/Inter-{weight}.ttf")).unwrap();
        }
        fonts
    });
    let resolvers = Resolvers { font: &fonts, ..Resolvers::default() };
    let tree = Tree::from_str(svg, &usvg::Options::default(), &resolvers).unwrap();
    let mut texts = Vec::new();
    collect(tree.root(), &mut texts);
    (tree.size(), texts)
}

fn collect(group: &Group, texts: &mut Vec<(String, usvg::Rect)>) {
    for node in group.children() {
        match node {
            Node::Group(group) => collect(group, texts),
            Node::Text(text) => {
                let content = text.chunks().iter().map(|chunk| chunk.text()).collect();
                texts.push((content, node.abs_bounding_box().expect("the text has some ink")));
            }
            _ => {}
        }
    }
}

/// Every vertical segment of the paths: poles, graduations, sides of the frames.
fn uprights(svg: &str) -> Vec<(f32, f32, f32)> {
    let paths = svg.lines().filter_map(|line| line.strip_prefix("<path d=\"")?.split('"').next());
    let number = |text: &str| text.parse::<f32>().unwrap();
    paths
        .flat_map(|data| data.split('M').skip(1))
        .filter_map(|segment| {
            let (start, rest) = segment.split_once(['v', 'V'])?;
            let (x, y) = start.split_once(' ')?;
            let end = if segment.contains('v') { number(y) + number(rest) } else { number(rest) };
            Some((number(x), number(y).min(end), number(y).max(end)))
        })
        .collect()
}

fn assert_clean(source: &str) {
    let svg = drawn(source).unwrap_or_else(|problem| panic!("{problem}"));
    let (size, texts) = boxes(&svg);
    let uprights = uprights(&svg);
    let bars = areas(&svg);
    for (index, (text, area)) in texts.iter().enumerate() {
        let inside = area.left() >= 0.0 && area.right() <= size.width() && area.bottom() <= size.height();
        assert!(inside, "`{text}` leaves the drawing\n{source}");
        for (other, taken) in &texts[..index] {
            let overlap = area.left() < taken.right()
                && taken.left() < area.right()
                && area.top() < taken.bottom()
                && taken.top() < area.bottom();
            assert!(!overlap, "`{text}` touches `{other}`\n{source}");
        }
        let sides = [area.left(), area.top(), area.right(), area.bottom()].map(f64::from);
        let touches =
            |bar: &&[f64; 4]| sides[0] < bar[2] && bar[0] < sides[2] && sides[1] < bar[3] && bar[1] < sides[3];
        assert!(!bars.iter().any(|bar| touches(&bar)), "`{text}` touches a bar\n{source}");
        for &(x, top, bottom) in &uprights {
            let crossed = x > area.left() && x < area.right() && top < area.bottom() && bottom > area.top();
            assert!(!crossed, "a line at {x} crosses `{text}`\n{source}");
        }
    }
    for (index, a) in bars.iter().enumerate() {
        let overlap = |b: &[f64; 4]| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
        assert!(!bars[..index].iter().any(overlap), "two bars overlap\n{source}");
    }
    let smallest = 17.0 * 1200.0 / f64::from(size.width());
    assert!(smallest >= 11.0, "the texts are {smallest} pixels high on a page of 1200\n{source}");
}

#[test]
fn random_timelines_are_clean() {
    (0..100).for_each(|seed| assert_clean(&random_timeline(seed)));
}

#[test]
fn the_same_source_gives_the_same_bytes() {
    (0..10).for_each(|seed| assert_eq!(svg(&random_timeline(seed)), svg(&random_timeline(seed))));
}

/// Three days on the scale of a year: the bar is centred on them, and never higher than wide.
#[test]
fn a_short_period_is_not_drawn_as_an_event() {
    for options in ["", " [highlight]"] {
        let source = format!(
            "timeline \"T\"\nevent 2026-01-01 \"A\"\nperiod 2026-07-02..2026-07-04 \"B\"{options}\nevent 2026-12-31 \"C\""
        );
        let svg = compile(&source, Path::new("."), &Options::default()).unwrap().svg;
        let size = |line: &str, name: &str| -> Option<f64> {
            line.split_once(&format!(" {name}=\""))?.1.split_once('"')?.0.parse().ok()
        };
        let bars = svg.lines().filter(|line| line.starts_with("<rect") && line.contains("rx=\"3\""));
        let sizes: Vec<_> = bars.filter_map(|bar| Some((size(bar, "width")?, size(bar, "height")?))).collect();
        assert_eq!(sizes, [if options.is_empty() { (10.0, 10.0) } else { (14.0, 14.0) }], "{svg}");
    }
}
