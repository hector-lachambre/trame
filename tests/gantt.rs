//! Gantt charts: what their author sees when a schedule is wrong, dates and critical paths computed by hand, and what every
//! drawing guarantees.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, Text, drawn, texts};
use trame::editor::{Position, complete, occurrences, symbols};
use trame::{Options, compile, grid};

fn svg(source: &str) -> String {
    let compiled = compile(source, Path::new("."), &Options::default());
    let compiled = compiled.unwrap_or_else(|error| panic!("{}\n{source}", error.render("t.trame", source)));
    assert!(compiled.lock.is_none(), "nothing is searched, so there is nothing to keep");
    compiled.svg
}

/// The mistake is on the second line of the source, or on a later one. The schedule starts on a Monday.
#[track_caller]
fn assert_error(lines: &str, line: usize, message: &str, help: &str) {
    assert_source_error(&format!("gantt \"T\" [start: 2027-03-01]\n{lines}"), line, message, help);
}

#[track_caller]
fn assert_source_error(source: &str, line: usize, message: &str, help: &str) {
    let error = compile(source, Path::new("."), &Options::default()).expect_err(source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn a_task_has_a_duration() {
    assert_error("task a", 2, "`a` has no duration", "`milestone`");
    assert_error("task a [duration: 3]", 2, "`3` has no unit", "`3d` for days or `3w` for weeks");
    assert_error("task a [duration: 1.5w]", 2, "is not a duration", "a whole number");
    assert_error("task a [duration: 2m]", 2, "is not a duration", "in days or in weeks");
    assert_error("task a [duration: w]", 2, "is not a duration", "a whole number");
    assert_error("task a [duration: 0d]", 2, "at least a day", "`milestone`");
    assert_error("task a [duration: 1000d]", 2, "too long", "999 days");
    assert_error("task a [duration: -2d]", 2, "a number has no sign", "never negative");
    assert_error("task a [duration: \"2w\"]", 2, "is a word", "without quotes");
    assert_error("milestone a [duration: 2w]", 2, "not an option of `milestone`", "`date`");
}

#[test]
fn a_date_is_a_working_day() {
    assert_error("task a [duration: 1w, start: 2027-03-06]", 2, "is a Saturday", "`2027-03-08`");
    assert_error("milestone a [date: 2027-03-07]", 2, "is a Sunday", "`2027-03-08`");
    assert_error("milestone a [date: 2027-03]", 2, "is not a day", "the whole date");
    assert_error("milestone a [date: 2027-02-29]", 2, "does not exist", "28 days");
    assert_error("milestone a [date: 2027-02-26]", 2, "before the start", "`2027-03-01`");
    assert_source_error("gantt \"T\" [start: 2027-03-06]\ntask a [duration: 1d]", 1, "is a Saturday", "`2027-03-08`");
    let undated = "gantt \"T\"\nmilestone a [date: 2027-03-05]";
    assert_source_error(undated, 2, "the schedule has no start", "`[start: 2027-03-05]`");
}

#[test]
fn a_date_comes_after_what_it_waits_for() {
    let task = "task a [duration: 2w]\ntask b [duration: 1d, start: 2027-03-10]\na -> b";
    assert_error(task, 3, "`b` waits for `a`, which finishes on 2027-03-12", "`2027-03-15` or a later date");
    // A milestone is reached on the day its last task finishes.
    let milestone = "task a [duration: 2w]\nmilestone b [date: 2027-03-11]\na -> b";
    assert_error(milestone, 3, "`b` waits for `a`, which finishes on 2027-03-12", "`2027-03-12` or a later date");
    svg(&format!("gantt \"T\" [start: 2027-03-01]\n{}", milestone.replace("03-11", "03-12")));
}

#[test]
fn tasks_that_wait_for_each_other_are_named() {
    let tasks = "task a [duration: 1w]\ntask b [duration: 1w]\ntask c [duration: 1w]\ntask d [duration: 1w]\n";
    let circle = "these tasks wait for each other: `b -> c -> d -> b`";
    // Whatever the order of the links, the circle starts at its first task, and its last link is the one underlined.
    assert_error(&format!("{tasks}a -> b -> c -> d\nd -> b"), 7, circle, "remove one of these");
    assert_error(&format!("{tasks}d -> b\nc -> d\na, b -> c"), 6, circle, "remove one of these");
    let circle = "`a -> b -> c -> d -> a`";
    assert_error(&format!("{tasks}a -> b\nb -> c\nc -> d\nd -> a"), 9, circle, "remove one of these");
    assert_error(&format!("{tasks}d -> a\na -> b\nb -> c\nc -> d"), 6, circle, "remove one of these");
    assert_error(&format!("{tasks}a -> b\nb -> a"), 7, "`a -> b -> a`", "remove one of these");
    assert_error(&format!("{tasks}a -> a"), 6, "`a` cannot depend on itself", "`design -> build`");
}

#[test]
fn a_dependency_is_a_plain_link() {
    let tasks = "task a [duration: 1w]\ntask b [duration: 1w]\n";
    assert_error(&format!("{tasks}a ..> b"), 4, "is written `->`", "starts after it");
    assert_error(&format!("{tasks}a <-> b"), 4, "is written `->`", "starts after it");
    assert_error(&format!("{tasks}a -> b \"then\""), 4, "has no label", "`description`");
    assert_error(&format!("{tasks}a -> b ->"), 4, "expected the element the link points to", "");
    assert_error(&format!("{tasks}a, b"), 4, "expected a link", "`a, b -> c`");
    assert_error(&format!("{tasks}a -> design"), 4, "`design` is not declared", "`task design`");
}

#[test]
fn a_schedule_has_only_tasks_milestones_and_sections() {
    let task = "task a [duration: 1w]";
    assert_error(&format!("group g {{\n{task}\n}}"), 2, "not a statement of `gantt`", "`section \"Title\" {`");
    assert_error(&format!("{task}\ngrid {{\na\n}}"), 3, "not a statement of `gantt`", "the dates");
    assert_error("period 2027-01..2027-02 \"A\"", 2, "not a statement of `gantt`", "`duration`");
    assert_error("event 2027-01 \"A\"", 2, "not a statement of `gantt`", "`milestone`");
    assert_error("section \"S\" {\n}", 2, "is empty", "between its braces");
    assert_error(&format!("section \"S\" {{\n{task}\n}}\n{task}"), 5, "outside of it", "of its own");
    assert_error(&format!("{task}\n{task}"), 3, "declared twice", "its own name");
    let error = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap_err();
    assert!(error("gantt \"T\"").help.unwrap().contains("task design"));
    assert!(error("gantt \"T\" [links: curved]").message.contains("`links` is not an option of `gantt`"));
    assert!(grid(&format!("gantt \"T\"\n{task}"), &Options::default()).unwrap_err().message.contains("no grid"));
}

const CRITICAL: &str = "#3E536B";
const ORDINARY: &str = "#E6EEF6";

/// A bar or a diamond.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    is_critical: bool,
}

fn value(line: &str, name: &str) -> f64 {
    let rest = line.split(&format!(" {name}=\"")).nth(1).unwrap_or_else(|| panic!("no `{name}` in {line}"));
    rest.split('"').next().unwrap().parse().unwrap()
}

/// The points of a path made of straight lines, whose bends are arcs.
fn points(data: &str) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for part in data.split(['M', 'L', 'A', 'Z']).filter(|part| !part.is_empty()) {
        let numbers: Vec<f64> = part.split(' ').map(|number| number.parse().unwrap()).collect();
        points.push((numbers[numbers.len() - 2], numbers[numbers.len() - 1]));
    }
    points
}

/// The shapes of the rows, from top to bottom.
fn shapes(svg: &str) -> Vec<Shape> {
    let axis =
        texts(svg).1.iter().find(|text| text.content == "Task").map_or(0.0, |text| f64::from(text.area.bottom()));
    let mut shapes = Vec::new();
    for line in svg.lines() {
        let fill = [CRITICAL, ORDINARY].into_iter().find(|fill| line.contains(&format!("fill=\"{fill}\"")));
        let Some(fill) = fill else { continue };
        let is_critical = fill == CRITICAL;
        // The outline of an ordinary shape is drawn inside it.
        let outline = if is_critical { 0.0 } else { 0.75 };
        let (left, top, right, bottom) = if line.starts_with("<rect x=") {
            let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| value(line, name));
            (x, y, x + width, y + height)
        } else if line.starts_with("<path d=\"M") && line.contains("Z\"") {
            let points = points(line.split('"').nth(1).unwrap());
            // An arrowhead has three.
            let [left, top, right, bottom] = points[..] else { continue };
            (left.0, top.1, right.0, bottom.1)
        } else {
            continue;
        };
        if top > axis {
            shapes.push(Shape {
                left: left - outline,
                top: top - outline,
                right: right + outline,
                bottom: bottom + outline,
                is_critical,
            });
        }
    }
    shapes.sort_by(|a, b| a.top.total_cmp(&b.top));
    shapes
}

/// The corners of every dependency, and whether it is on the critical path. All the lines of a kind are in one path.
fn links(svg: &str) -> Vec<(Vec<(f64, f64)>, bool)> {
    let is_links =
        |line: &&str| line.starts_with("<path d=\"M") && line.contains("fill=\"none\"") && line.contains('L');
    let lines = |path: &str| -> Vec<Vec<(f64, f64)>> {
        path.split('"').nth(1).unwrap().split('M').skip(1).map(points).collect()
    };
    svg.lines()
        .filter(is_links)
        .flat_map(|path| lines(path).into_iter().map(|line| (line, path.contains("stroke-width=\"2.5\""))))
        .collect()
}

/// The dates written on the row of each shape.
fn dates(svg: &str) -> Vec<String> {
    let texts = texts(svg).1;
    let right = texts.iter().find(|text| text.content == "Dates").unwrap().area.right();
    let is_on_the_row = |text: &&Text, shape: &Shape| {
        let middle = f64::midpoint(shape.top, shape.bottom);
        (text.area.right() - right).abs() < 3.0
            && f64::from(text.area.top()) < middle
            && middle < f64::from(text.area.bottom())
    };
    let written = |shape: &Shape| texts.iter().find(|text| is_on_the_row(text, shape)).unwrap().content.clone();
    shapes(svg).iter().map(written).collect()
}

fn critical(svg: &str) -> Vec<bool> {
    shapes(svg).iter().map(|shape| shape.is_critical).collect()
}

#[test]
fn each_task_starts_when_the_last_one_before_it_is_finished() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\n\
                   task lease [duration: 1w]\ntask works [duration: 4w]\ntask network [duration: 2w]\n\
                   task move [duration: 3d]\nmilestone opening\n\
                   lease -> works -> move -> opening\nlease -> network -> move");
    assert_eq!(dates(&svg), ["1 to 5 Mar", "8 Mar to 2 Apr", "8 to 19 Mar", "5 to 7 Apr", "7 Apr"]);
    assert_eq!(critical(&svg), [true, true, false, true, true]);
    assert_eq!(links(&svg).iter().filter(|link| link.1).count(), 3, "one link of the critical path for each step");
    assert_eq!(links(&svg).len(), 5);
}

/// The example of every course on the critical path method: A 3, B 4, C 2, D 5, E 1, F 2, where the end is at 14.
#[test]
fn the_critical_path_is_the_longest_one() {
    let svg = svg("gantt \"T\"\n\
                   task a [duration: 3d]\ntask b [duration: 4d]\ntask c [duration: 2d]\n\
                   task d [duration: 5d]\ntask e [duration: 1d]\ntask f [duration: 2d]\n\
                   a -> b, c\nb -> d\nc -> e\nd, e -> f");
    assert_eq!(dates(&svg), ["Days 1 to 3", "Days 4 to 7", "Days 4 to 5", "Days 8 to 12", "Day 6", "Days 13 to 14"]);
    assert_eq!(critical(&svg), [true, true, false, true, false, true]);
    // C can wait for 6 days, and E too: both slacks stop where D does.
    let ends: Vec<f64> = slacks(&svg);
    let stop = shapes(&svg)[3].right;
    assert!(ends.iter().all(|end| (end - stop).abs() < 0.02 || (end - (stop - day(&svg))).abs() < 0.02), "{ends:?}");
    assert_eq!(ends.len(), 2);
}

/// Where each slack stops.
fn slacks(svg: &str) -> Vec<f64> {
    let is_slack = |line: &&str| line.starts_with("<path d=\"M") && line.contains("v8\"");
    let ends = svg.lines().filter(is_slack).skip(1);
    ends.map(|line| line.split('H').nth(1).unwrap().split('M').next().unwrap().parse().unwrap()).collect()
}

/// The width of a day, from the first bar of the example above.
fn day(svg: &str) -> f64 {
    let first = shapes(svg)[0];
    (first.right - first.left) / 3.0
}

#[test]
fn two_paths_can_be_critical() {
    let svg = svg("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 5d]\ntask c [duration: 4d]\n\
                   milestone end\na, b, c -> end");
    assert_eq!(critical(&svg), [true, true, false, true]);
    assert_eq!(links(&svg).iter().filter(|link| link.1).count(), 2);
}

#[test]
fn an_imposed_date_holds_what_comes_before_and_after() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\n\
                   task a [duration: 1w]\ntask audit [duration: 2d, start: 2027-03-16]\ntask b [duration: 1w]\n\
                   a -> audit -> b");
    assert_eq!(dates(&svg), ["1 to 5 Mar", "16 to 17 Mar", "18 to 24 Mar"]);
    // The first task can be late until the audit, which does not move.
    assert_eq!(critical(&svg), [false, true, true]);
    assert_eq!(slacks(&svg).len(), 1);
}

/// Working days across weekends, the end of February, of a leap February, and of a year.
#[test]
fn a_week_has_five_working_days() {
    let last = |start: &str, duration: &str| {
        let svg =
            svg(&format!("gantt \"T\" [start: {start}]\ntask a [duration: {duration}]\ntask b [duration: 1d]\na -> b"));
        dates(&svg)
    };
    assert_eq!(last("2027-03-03", "3d"), ["3 to 5 Mar", "8 Mar"]);
    assert_eq!(last("2027-03-03", "1w"), ["3 to 9 Mar", "10 Mar"]);
    assert_eq!(last("2027-03-05", "2d"), ["5 to 8 Mar", "9 Mar"]);
    assert_eq!(last("2027-02-24", "3d"), ["24 to 26 Feb", "1 Mar"]);
    assert_eq!(last("2028-02-28", "2d"), ["28 to 29 Feb", "1 Mar"]);
    assert_eq!(last("2027-12-30", "2d"), ["30 to 31 Dec 2027", "3 Jan 2028"]);
    // The clocks change on 28 March in Europe: a day is a day.
    assert_eq!(last("2027-03-26", "1d"), ["26 Mar", "29 Mar"]);
}

#[test]
fn a_milestone_takes_no_time() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\n\
                   milestone kickoff\ntask a [duration: 1w]\nmilestone done\ntask b [duration: 1d]\n\
                   milestone board [date: 2027-03-10]\ntask c [duration: 1d]\n\
                   kickoff -> a -> done -> b -> board -> c");
    assert_eq!(dates(&svg), ["1 Mar", "1 to 5 Mar", "5 Mar", "8 Mar", "10 Mar", "11 Mar"]);
}

/// It stands at the end of the day, before a weekend too, right under the end of the task that it waits for.
#[test]
fn a_milestone_is_reached_straight_on_its_point() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\ntask a [duration: 1w]\nmilestone done\na -> done");
    let [bar, diamond] = shapes(&svg)[..] else { panic!("a bar and a diamond") };
    let point = f64::midpoint(diamond.left, diamond.right);
    assert!((point - bar.right).abs() < 0.02, "{point} {}", bar.right);
    let (line, _) = &links(&svg)[0];
    assert!(line.len() == 2 && line.iter().all(|(x, _)| (x - point).abs() < 0.02), "{line:?}");
}

#[test]
fn weeks_are_counted_when_every_task_lasts_whole_ones() {
    let weeks = svg("gantt \"T\"\ntask a [duration: 10d]\ntask b [duration: 1w]\nmilestone end\na -> b -> end");
    assert_eq!(dates(&weeks), ["Weeks 1 to 2", "Week 3", "Week 3"]);
    let days = svg("gantt \"T\"\ntask a [duration: 2w]\ntask b [duration: 6d]\na -> b");
    assert_eq!(dates(&days), ["Days 1 to 10", "Days 11 to 16"]);
}

#[test]
fn positions_are_proportional_to_time() {
    let svg = svg(
        "gantt \"T\" [start: 2027-03-01]\ntask a [duration: 1w]\ntask b [duration: 2w]\ntask c [duration: 1d]\na -> b -> c",
    );
    let shapes = shapes(&svg);
    let width = |shape: Shape| shape.right - shape.left;
    // 5 days of work, then 12 days with the weekend in the middle, then 1.
    assert!((width(shapes[0]) / 5.0 - width(shapes[1]) / 12.0).abs() < 0.05, "{shapes:?}");
    assert!((width(shapes[0]) / 5.0 - width(shapes[2])).abs() < 0.05, "{shapes:?}");
    // Without a date there is no weekend.
    let undated = self::shapes(&self::svg("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 2w]\na -> b"));
    assert!((2.0 * width(undated[0]) - width(undated[1])).abs() < 0.05, "{undated:?}");
    assert!((undated[0].right - undated[1].left).abs() < 0.05, "{undated:?}");
}

#[test]
fn a_repeated_dependency_is_drawn_once() {
    let tasks = "gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 1w]\ntask c [duration: 1w]\n";
    assert_eq!(svg(&format!("{tasks}a -> b -> c")), svg(&format!("{tasks}a -> b -> c\na -> b\nb -> c")));
}

#[test]
fn the_legend_explains_only_what_there_is_to_tell_apart() {
    let legend = |source: &str| texts(&svg(source)).1.iter().any(|text| text.content == "Critical path");
    assert!(!legend("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 1w]\na -> b"));
    assert!(legend("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 2w]"));
}

/// Durations, sections, dates and dependencies of every form. The tasks are not in the order of their dependencies.
fn random_schedule(seed: u64) -> String {
    const TITLES: [&str; 8] = [
        "Design",
        "Sign the contract with the carrier",
        "Internationalisation",
        "Train the 24 operators of the two shifts",
        "Tests",
        "Pilot",
        "Electricity",
        "Move the archives of the second floor",
    ];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 11);
    let count = 1 + random.below(if seed.is_multiple_of(4) { 40 } else { 14 });
    let starts = ["", "start: 2027-03-03", "start: 2027-12-20", "start: 2028-02-25"];
    let start = random.pick(&starts);
    let highlight = random.below(count + 6);
    let is_short = random.below(2) == 0;
    let mut options = vec![start];
    options.extend((highlight < count).then_some("legend-highlight: \"The one to see\""));
    options.retain(|option| !option.is_empty());
    let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
    let mut source = format!("gantt \"Random {seed}\"{options}\n");
    // Half of the schedules do not declare their tasks in the order of the dependencies.
    let mut order: Vec<usize> = (0..count).collect();
    if random.below(2) == 0 {
        (1..count).for_each(|last| order.swap(last, random.below(last + 1)));
    }
    let mut in_section = false;
    for task in order {
        if random.below(6) == 0 {
            let _ = writeln!(source, "{}section \"Part {task}\" {{", if in_section { "}\n" } else { "" });
            in_section = true;
        }
        let mut options = Vec::new();
        let is_milestone = random.below(6) == 0;
        if !is_milestone {
            let unit = if is_short || random.below(3) == 0 { "d" } else { "w" };
            options.push(format!("duration: {}{unit}", 1 + random.below(8)));
        }
        options.extend((random.below(5) == 0).then(|| "description: \"agreed with the two teams\"".to_owned()));
        options.extend((highlight == task).then(|| "highlight".to_owned()));
        let word = if is_milestone { "milestone" } else { "task" };
        let options = if options.is_empty() { String::new() } else { format!(" [{}]", options.join(", ")) };
        let _ = writeln!(source, "{word} t{task} \"{}\"{options}", random.pick(&TITLES));
    }
    if in_section {
        source.push_str("}\n");
    }
    // A task only waits for those of a lower number, so there is no circle.
    for _ in 0..random.below(count + count / 2 + 1) {
        let (a, b) = (random.below(count), random.below(count));
        if a != b {
            let _ = writeln!(source, "t{} -> t{}", a.min(b), a.max(b));
        }
    }
    source
}

fn check(seed: u64) -> Result<(), String> {
    let source = random_schedule(seed);
    let svg = drawn(&source)?;
    let fail = |what: String| Err(format!("{what}\n{source}"));
    let shapes = shapes(&svg);
    let count = source.lines().filter(|line| line.starts_with("task") || line.starts_with("milestone")).count();
    if shapes.len() != count {
        return fail(format!("{} shapes for {count} tasks", shapes.len()));
    }
    let mut written: Vec<&str> = source.lines().filter(|line| line.contains(" -> ")).collect();
    written.sort_unstable();
    written.dedup();
    let links = links(&svg);
    if links.len() != written.len() {
        return fail(format!("{} links for {} dependencies", links.len(), written.len()));
    }
    let texts = texts(&svg).1;
    for (line, _) in &links {
        for pair in line.windows(2) {
            let ((x1, x2), (y1, y2)) = (
                (pair[0].0.min(pair[1].0), pair[0].0.max(pair[1].0)),
                (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1)),
            );
            let enters =
                |left: f64, top: f64, right: f64, bottom: f64| x1 < right && left < x2 && y1 < bottom && top < y2;
            if shapes.iter().any(|s| {
                let is_diamond = (s.right - s.left - s.bottom + s.top).abs() < 0.1;
                // A link touches the sides of a diamond, inside the box around it.
                let inset = if is_diamond { 7.0 } else { 0.1 };
                enters(s.left + inset, s.top + inset, s.right - inset, s.bottom - inset)
            }) {
                return fail(format!("a link goes through a shape: {pair:?}"));
            }
            let is_over = |text: &Text| {
                let [left, top, right, bottom] =
                    [text.area.left(), text.area.top(), text.area.right(), text.area.bottom()].map(f64::from);
                enters(left, top, right, bottom)
            };
            if let Some(text) = texts.iter().find(|text| is_over(text)) {
                return fail(format!("a link goes over `{}`", text.content));
            }
        }
    }
    Ok(())
}

#[test]
fn random_schedules_are_clean() {
    let failures: Vec<String> = (0..100).filter_map(|seed| check(seed).err()).collect();
    assert!(failures.is_empty(), "{} failures\n{}", failures.len(), failures[..failures.len().min(3)].join("\n\n"));
}

#[test]
fn a_large_schedule_is_clean() {
    let mut source = "gantt \"Large\" [start: 2027-01-04]\n".to_owned();
    for task in 0..60 {
        let _ = writeln!(source, "task t{task} \"Task number {task}\" [duration: {}d]", 1 + task * 7 % 11);
    }
    for task in 3..60 {
        let _ = writeln!(source, "t{}, t{} -> t{task}", task - 3, task * 5 / 7);
    }
    let svg = drawn(&source).unwrap_or_else(|problem| panic!("{problem}"));
    assert_eq!(shapes(&svg).len(), 60);
}

#[test]
fn the_same_source_gives_the_same_bytes() {
    (0..10).for_each(|seed| assert_eq!(svg(&random_schedule(seed)), svg(&random_schedule(seed))));
}

#[test]
fn an_editor_knows_the_tasks() {
    let source = "gantt \"T\" [start: 2027-03-01]\nsection \"Build\" {\n  task design [duration: 1w]\n  \
                  task build [duration: 2w, \n}\ndesign -> build";
    let labels = |line: usize, column: usize| -> Vec<String> {
        complete(source, Position { line, column }).1.into_iter().map(|completion| completion.label).collect()
    };
    assert_eq!(labels(4, 29), ["start", "description", "highlight"]);
    assert_eq!(labels(6, 11), ["design", "build"]);
    let found = occurrences(source, Position { line: 6, column: 2 });
    let places: Vec<_> = found.iter().map(|o| (o.span.line, o.span.column, o.is_declaration)).collect();
    assert_eq!(places, [(3, 8, true), (6, 1, false)]);
    let outline = symbols("gantt \"T\"\nsection \"Build\" {\n  task design [duration: 1w]\n}");
    assert_eq!((outline[0].title.as_str(), outline[0].children[0].title.as_str()), ("Build", "design"));
}
