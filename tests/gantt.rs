//! Gantt charts: what their author sees when a schedule is wrong, dates and critical paths computed by hand, and what every
//! drawing guarantees.

mod common;

use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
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

/// A bar or a diamond, and what is written about it.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    left: f64,
    right: f64,
    is_critical: bool,
    texts: Vec<String>,
    /// What a browser shows under the pointer.
    title: String,
}

impl Row {
    fn middle(&self) -> f64 {
        f64::midpoint(self.left, self.right)
    }

    /// The names of the tasks it waits for.
    fn before(&self) -> &str {
        self.title.strip_prefix("After ").unwrap_or_default()
    }
}

/// The rows from top to bottom: a shape comes just before its texts.
fn rows(svg: &str) -> Vec<Row> {
    let value = |line: &str, name: &str| -> f64 {
        let rest = line.split(&format!(" {name}=\"")).nth(1).unwrap_or_else(|| panic!("no `{name}` in {line}"));
        rest.split('"').next().unwrap().parse().unwrap()
    };
    let shape = |line: &str| -> Option<(f64, f64)> {
        if line.starts_with("<rect x=") && line.contains(" rx=\"3\"") {
            // The outline of a bar with some slack is drawn inside it.
            let outline = if line.contains("stroke-width") { 0.625 } else { 0.0 };
            let (left, width) = (value(line, "x"), value(line, "width"));
            return Some((left - outline, left + width + outline));
        }
        let (start, half) = line.strip_prefix("<path d=\"M")?.split_once('l').filter(|_| line.contains("Z\""))?;
        let x: f64 = start.split(' ').next()?.parse().ok()?;
        let half: f64 = half.split(' ').next()?.parse().ok()?;
        Some((x - half, x + half))
    };
    let plain = |text: &str| text.replace("&amp;", "&");
    let mut rows: Vec<Row> = Vec::new();
    let mut title = String::new();
    for line in svg.lines() {
        if let Some(text) = line.strip_prefix("<g><title>") {
            title = plain(text.trim_end_matches("</title>"));
        } else if let Some((left, right)) = shape(line) {
            rows.push(Row {
                left,
                right,
                is_critical: line.contains("fill=\"#244EDD\""),
                texts: Vec::new(),
                title: std::mem::take(&mut title),
            });
        } else if let (Some(text), Some(row)) = (line.strip_prefix("<text"), rows.last_mut()) {
            row.texts.push(plain(text.split_once('>').unwrap().1.trim_end_matches("</text>")));
        }
    }
    rows.retain(|row| row.texts[0] != "Critical path" && !row.texts[0].starts_with("With slack"));
    rows
}

/// The dates of each row, which follow a name written on one line.
fn dates(svg: &str) -> Vec<String> {
    rows(svg).into_iter().map(|row| row.texts[1].clone()).collect()
}

fn critical(svg: &str) -> Vec<bool> {
    rows(svg).iter().map(|row| row.is_critical).collect()
}

/// What stands on the right of the title: when everything is finished, and what finishes last.
fn end(svg: &str) -> (String, String) {
    let texts = texts(svg).1;
    let right = texts.iter().map(|text| text.area.right()).fold(0.0, f32::max);
    let top = texts.iter().filter(|text| text.area.right() > right - 4.0 && text.area.top() < 120.0);
    let [value, meaning] = top.map(|text| text.content.clone()).collect::<Vec<_>>().try_into().unwrap();
    (value, meaning)
}

#[test]
fn each_task_starts_when_the_last_one_before_it_is_finished() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\n\
                   task lease [duration: 1w]\ntask works [duration: 4w]\ntask network [duration: 2w]\n\
                   task move [duration: 3d]\nmilestone opening\n\
                   lease -> works -> move -> opening\nlease -> network -> move");
    let network = "8 to 19 Mar, 10 days of slack";
    assert_eq!(dates(&svg), ["1 to 5 Mar", "8 Mar to 2 Apr", network, "5 to 7 Apr", "7 Apr"]);
    assert_eq!(critical(&svg), [true, true, false, true, true]);
    let rows = rows(&svg);
    let before: Vec<&str> = rows.iter().map(Row::before).collect();
    assert_eq!(before, ["", "Lease", "Lease", "Works, Network", "Move"]);
    assert_eq!(end(&svg), ("7 Apr 2027".to_owned(), "Opening".to_owned()));
}

/// The example of every course on the critical path method: A 3, B 4, C 2, D 5, E 1, F 2, where the end is at 14.
#[test]
fn the_critical_path_is_the_longest_one() {
    let svg = svg("gantt \"T\"\n\
                   task a [duration: 3d]\ntask b [duration: 4d]\ntask c [duration: 2d]\n\
                   task d [duration: 5d]\ntask e [duration: 1d]\ntask f [duration: 2d]\n\
                   a -> b, c\nb -> d\nc -> e\nd, e -> f");
    let expected = [
        "Days 1 to 3",
        "Days 4 to 7",
        "Days 4 to 5, 6 days of slack",
        "Days 8 to 12",
        "Day 6, 6 days of slack",
        "Days 13 to 14",
    ];
    assert_eq!(dates(&svg), expected);
    assert_eq!(critical(&svg), [true, true, false, true, false, true]);
    assert_eq!(end(&svg), ("14 days".to_owned(), "F".to_owned()));
}

#[test]
fn two_paths_can_be_critical() {
    let svg = svg("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 5d]\ntask c [duration: 4d]\n\
                   milestone end\na, b, c -> end");
    assert_eq!(critical(&svg), [true, true, false, true]);
    assert_eq!(dates(&svg)[2], "Days 1 to 4, 1 day of slack");
}

#[test]
fn an_imposed_date_holds_what_comes_before_and_after() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\n\
                   task a [duration: 1w]\ntask audit [duration: 2d, start: 2027-03-16]\ntask b [duration: 1w]\n\
                   a -> audit -> b");
    // The first task can be late until the audit, which does not move.
    assert_eq!(dates(&svg), ["1 to 5 Mar, 6 days of slack", "16 to 17 Mar", "18 to 24 Mar"]);
    assert_eq!(critical(&svg), [false, true, true]);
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
    let slack = ", 2 days of slack";
    let before = ["1 Mar", "1 to 5 Mar", "5 Mar", "8 Mar"].map(|date| format!("{date}{slack}"));
    assert_eq!(dates(&svg)[..4], before);
    assert_eq!(dates(&svg)[4..], ["10 Mar", "11 Mar"]);
}

/// It stands at the end of the day, before a weekend too: right at the end of the task that it waits for.
#[test]
fn a_milestone_stands_where_the_last_task_stops() {
    let svg = svg("gantt \"T\" [start: 2027-03-01]\ntask a [duration: 1w]\nmilestone done\na -> done");
    let [bar, diamond] = &rows(&svg)[..] else { panic!("a bar and a diamond") };
    assert!((diamond.middle() - bar.right).abs() < 0.02, "{diamond:?} {bar:?}");
}

#[test]
fn weeks_are_counted_when_every_task_lasts_whole_ones() {
    let weeks =
        svg("gantt \"T\"\ntask a [duration: 10d]\ntask b [duration: 1w]\ntask c [duration: 1w]\nmilestone end\n\
                     a -> b -> end\nc -> end");
    assert_eq!(dates(&weeks), ["Weeks 1 to 2", "Week 3", "Week 1, 2 weeks of slack", "Week 3"]);
    assert_eq!(end(&weeks), ("3 weeks".to_owned(), "End".to_owned()));
    let days = svg("gantt \"T\"\ntask a [duration: 2w]\ntask b [duration: 6d]\na -> b");
    assert_eq!(dates(&days), ["Days 1 to 10", "Days 11 to 16"]);
}

/// A week of work has the same length wherever it starts: the weekends take no room.
#[test]
fn positions_are_proportional_to_working_days() {
    for start in ["", " [start: 2027-03-03]"] {
        let svg = svg(&format!(
            "gantt \"T\"{start}\ntask a [duration: 1w]\ntask b [duration: 2w]\ntask c [duration: 1d]\na -> b -> c"
        ));
        let rows = rows(&svg);
        let day = (rows[0].right - rows[0].left) / 5.0;
        for (row, (from, to)) in rows.iter().zip([(0.0, 5.0), (5.0, 15.0), (15.0, 16.0)]) {
            let expected = (rows[0].left + from * day, rows[0].left + to * day);
            assert!((row.left - expected.0).abs() < 0.05 && (row.right - expected.1).abs() < 0.05, "{rows:?}");
        }
    }
}

#[test]
fn a_repeated_dependency_is_written_once() {
    let tasks = "gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 1w]\ntask c [duration: 1w]\n";
    assert_eq!(svg(&format!("{tasks}a -> b -> c")), svg(&format!("{tasks}a -> b -> c\na -> b\nb -> c")));
}

/// Two tasks of the same name are told apart by their sections where another one waits for them.
#[test]
fn a_shared_name_comes_with_its_section() {
    let svg = svg("gantt \"T\"\nsection \"One\" {\ntask a \"Tests\" [duration: 1w]\n}\n\
                   section \"Two\" {\ntask b \"Tests\" [duration: 1w]\ntask c \"Pilot\" [duration: 1w]\ntask d [duration: 1w]\n}\n\
                   a, b -> c -> d");
    let rows = rows(&svg);
    assert_eq!(rows[2].before(), "Tests (One), Tests (Two)");
    assert_eq!(rows[3].before(), "Pilot");
}

#[test]
fn a_section_says_when_it_starts_and_stops() {
    let svg =
        svg("gantt \"T\" [start: 2027-03-01]\nsection \"One\" {\ntask b [duration: 1w]\ntask a [duration: 1w]\n}\n\
                   section \"Two\" {\ntask c [duration: 2d]\n}\na -> b -> c");
    let texts: Vec<String> = texts(&svg).1.into_iter().map(|text| text.content).collect();
    let after = |title: &str| &texts[texts.iter().position(|text| text == title).unwrap() + 1];
    assert_eq!((after("One").as_str(), after("Two").as_str()), ("1 to 12 Mar", "15 to 16 Mar"));
}

/// The end is what the reader should see first, then a milestone, then the only task that finishes last.
#[test]
fn the_end_has_a_name() {
    let meaning = |tasks: &str| end(&svg(&format!("gantt \"T\"\n{tasks}"))).1;
    let (a, b) = ("task a [duration: 1w]\n", "task b [duration: 1w]\n");
    assert_eq!(meaning(&format!("{a}task b [duration: 2w]")), "B");
    assert_eq!(meaning(&format!("{a}{b}")), "End of the project");
    assert_eq!(meaning(&format!("{a}{b}milestone done\na -> done")), "Done");
    assert_eq!(meaning(&format!("{a}task b [duration: 1w, highlight]\nmilestone done\na -> done")), "B");
}

#[test]
fn the_highlight_is_explained_on_its_row() {
    let svg = svg(
        "gantt \"T\" [legend-highlight: \"What we wait for\"]\ntask a [duration: 1w, highlight]\ntask b [duration: 1w]",
    );
    let rows = rows(&svg);
    let is_explained = |row: &Row| row.texts.iter().any(|text| text == "What we wait for");
    assert!(is_explained(&rows[0]) && !is_explained(&rows[1]), "{rows:?}");
}

#[test]
fn the_legend_explains_only_what_there_is_to_tell_apart() {
    let legend = |source: &str| texts(&svg(source)).1.iter().any(|text| text.content == "Critical path");
    assert!(!legend("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 1w]\na -> b"));
    assert!(legend("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 2w]"));
    // The scale has no weekends: what is counted in days says so.
    let says_days = |source: &str| svg(source).contains(">With slack, in working days<");
    assert!(says_days("gantt \"T\"\ntask a [duration: 3d]\ntask b [duration: 2w]"));
    assert!(!says_days("gantt \"T\"\ntask a [duration: 1w]\ntask b [duration: 2w]"));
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

/// Every task has its row, in the order of the source, and names all those it waits for.
fn check(seed: u64) -> Result<(), String> {
    let source = random_schedule(seed);
    let rows = rows(&drawn(&source)?);
    let fail = |what: String| Err(format!("{what}\n{source}"));
    let tasks: Vec<(&str, &str)> = (source.lines())
        .filter(|line| line.starts_with("task") || line.starts_with("milestone"))
        .map(|line| (line.split(' ').nth(1).unwrap(), line.split('"').nth(1).unwrap()))
        .collect();
    if rows.len() != tasks.len() {
        return fail(format!("{} rows for {} tasks", rows.len(), tasks.len()));
    }
    let rank = |name: &str| tasks.iter().position(|task| task.0 == name).unwrap();
    for (row, (_, title)) in rows.iter().zip(&tasks) {
        if !row.texts.join(" ").starts_with(title) {
            return fail(format!("`{title}` is not on the row of {:?}", row.texts));
        }
    }
    for (from, to) in source.lines().filter_map(|line| line.split_once(" -> ")) {
        let (before, title) = (rows[rank(to)].before(), tasks[rank(from)].1);
        if !before.contains(title) {
            return fail(format!("`{to}` waits for `{title}`, and says `{before}`"));
        }
        // The place of a milestone is the middle of its diamond.
        let is_milestone = |name: &str| source.contains(&format!("milestone {name} "));
        let [from_row, to_row] = [from, to].map(|name| &rows[rank(name)]);
        let end = if is_milestone(from) { from_row.middle() } else { from_row.right };
        let start = if is_milestone(to) { to_row.middle() } else { to_row.left };
        if end > start + 0.05 {
            return fail(format!("`{to}` starts before `{from}` is finished"));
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
    assert_eq!(rows(&svg).len(), 60);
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
