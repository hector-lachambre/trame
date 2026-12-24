//! Swimlanes: the mistakes of the author, what the drawing guarantees, and random processes.

use std::fmt::Write;
use std::ops::Range;
use std::path::Path;

use trame::{Compiled, Options, compile, grid};

const CLAIM: &str = "swimlane \"Expense claim\"
lane employee {
  step submit
  step correct
}
lane manager {
  decision approve title \"Within budget?\"
}
lane finance title \"Finance team\" icon file {
  step pay
  event paid title \"Claim paid\"
}
submit -> approve
approve -> pay \"yes\"
approve -> correct \"no\"
correct -> approve
pay -> paid
";
const LANES: [&[&str]; 3] = [&["submit", "correct"], &["approve"], &["pay", "paid"]];

fn drawn(source: &str, options: &Options) -> Compiled {
    compile(source, Path::new("."), options).unwrap_or_else(|error| panic!("{}", error.render("test.trame", source)))
}

fn assert_error(source: &str, line: usize, message: &str, help: &str) {
    let error = compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong");
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn everything_stands_in_a_lane() {
    let start = "swimlane \"T\"\nlane a {\nstep x\n}\n";
    assert_error(&format!("{start}step y"), 5, "`y` is outside the lanes", "`lane employee {`, `step y`");
    assert_error("swimlane \"T\"\nlane a {\nstep x\nlane b {\nstep y\n}\n}", 4, "inside the lane `a`", "`}`");
    assert_error(&format!("{start}group g {{\nstep y\n}}"), 5, "has no groups", "`lane`");
    assert_error("swimlane \"T\"\nlane a {\ngroup g {\nstep x\n}\n}", 3, "has no groups", "`lane`");
    assert_error(&format!("{start}lane b {{\n}}"), 5, "the lane `b` is empty", "add an element");
    assert_error(&format!("{start}lane b {{\nstep y"), 5, "the lane `b` is never closed", "}");
    assert_error(&format!("{start}}}"), 5, "no open lane", "");
    assert_error("flowchart \"T\"\nlane a {\nstep x\n}", 2, "only exist in a swimlane", "`group`");
}

#[test]
fn a_lane_has_a_name_a_title_and_an_icon() {
    let lane = |header: &str| format!("swimlane \"T\"\n{header}\nstep x\n}}");
    assert_error(&lane("lane \"Finance team\" {"), 2, "the name of the lane", "`lane finance title");
    assert_error(&lane("lane finance"), 2, "expected `{`", "`lane finance title");
    assert_error(&lane("lane finance \"Finance\" {"), 2, "has no name", "`title");
    assert_error(&lane("lane finance description \"Paris\" {"), 2, "unknown field", "`title");
    assert_error(&lane("lane finance icon databse {"), 2, "unknown icon", "");
    assert_error(&lane("lane lane {"), 2, "word of the language", "`main-lane`");
    assert_error(&lane("lane x {"), 3, "declared twice", "own name");
    assert_error(&lane("lnae finance {"), 2, "not a statement", "`lane`");
}

#[test]
fn a_process_goes_one_way_from_step_to_step() {
    let start = "swimlane \"T\"\nlane a {\nstep x\n}\nlane b {\nstep y\n}\n";
    assert_error(&format!("{start}x <-> y"), 8, "goes one way", "`->`");
    assert_error(&format!("{start}x -> b"), 8, "`b` is a lane", "one of its elements");
    assert_error(&format!("{start}links curved"), 8, "right angles", "remove");
    assert_error(&format!("{start}highlight b"), 8, "`b` is a lane", "the one element");
    assert_error("swimlane \"T\"\nlane a {\nservice x\n}", 3, "does not belong in `swimlane`", "`step`, `decision`");
    assert_eq!(drawn(&format!("{start}x ..> y"), &Options::default()).warnings.len(), 1);
}

/// The rows and the columns that each lane covers in a grid.
fn spans(grid: &str, lanes: &[&[&str]]) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let rows: Vec<Vec<&str>> =
        grid.lines().filter(|line| line.starts_with("  ")).map(|line| line.split_whitespace().collect()).collect();
    let cells = |lane: &&[&str]| {
        let lane = lane.to_vec();
        let named = move |(_, name): &(usize, &&str)| lane.contains(*name);
        let cells = rows.iter().enumerate().flat_map(move |(y, row)| {
            let found: Vec<_> = row.iter().enumerate().filter(&named).map(|(x, _)| (x, y)).collect();
            found
        });
        cells.collect::<Vec<_>>()
    };
    let span = |values: Vec<usize>| *values.iter().min().unwrap()..values.iter().max().unwrap() + 1;
    let along = |pick: fn(&(usize, usize)) -> usize| {
        lanes.iter().map(|lane| span(cells(lane).iter().map(pick).collect())).collect::<Vec<_>>()
    };
    (along(|cell| cell.1), along(|cell| cell.0))
}

fn in_order(spans: &[Range<usize>]) -> bool {
    spans.windows(2).all(|pair| pair[0].end <= pair[1].start)
}

#[test]
fn a_short_process_reads_from_left_to_right() {
    let (rows, columns) = spans(&grid(CLAIM, &Options::default()).unwrap(), &LANES);
    assert!(in_order(&rows), "{rows:?}");
    // The claim goes from its first step to its last one, and the correction waits for the decision.
    assert_eq!(columns[0].start, 0);
    assert!(columns[2].end > columns[1].end, "{columns:?}");
    assert_eq!(rows[1].len(), 1, "a lane is as high as it needs");
}

#[test]
fn the_process_goes_straight_on_beside_what_ends() {
    let source = "swimlane \"Return\"
lane customer {
  step request title \"Request a return\"
  step ship title \"Send the parcel\"
}
lane support {
  decision eligible title \"Within 30 days?\"
  step decline title \"Decline the return\"
  step label title \"Issue the return label\"
}
lane warehouse {
  step receive title \"Receive the parcel\"
}
request -> eligible
eligible -> decline \"no\"
eligible -> label \"yes\"
label -> ship
ship -> receive
";
    let (rows, _) = spans(&grid(source, &Options::default()).unwrap(), &[&["eligible", "label"], &["decline"]]);
    assert!(rows[0].len() == 1 && rows[0] != rows[1], "{rows:?}");
}

#[test]
fn a_long_process_reads_downward() {
    let mut source = "swimlane \"Long\"\n".to_owned();
    for lane in ["a", "b"] {
        let _ = writeln!(source, "lane {lane} {{");
        for step in 0..9 {
            let _ = writeln!(source, "step {lane}{step} title \"Check the documents\"");
        }
        source.push_str("}\n");
    }
    for step in 0..9 {
        let _ = writeln!(source, "a{step} -> b{step}");
        if step > 0 {
            let _ = writeln!(source, "b{} -> a{step}", step - 1);
        }
    }
    let lanes: [&[&str]; 2] = [
        &["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8"],
        &["b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8"],
    ];
    let (rows, columns) = spans(&grid(&source, &Options::default()).unwrap(), &lanes);
    assert!(in_order(&columns) && !in_order(&rows), "{rows:?} {columns:?}");
}

#[test]
fn the_grid_of_the_author_keeps_the_lanes() {
    let with = |rows: &str| format!("{CLAIM}grid {{\n{rows}\n}}");
    let bands = "submit . correct .\n. approve . .\n. . pay paid";
    let columns = "submit . .\n. approve .\ncorrect . pay\n. . paid";
    for rows in [bands, columns] {
        assert!(drawn(&with(rows), &Options::default()).lock.is_none());
    }
    let reversed = "pay . paid .\n. approve . .\nsubmit . correct .";
    assert_error(&with(reversed), 18, "the lanes are mixed", "in the order of the source");
    assert_error(&with("submit correct\napprove .\npay employee"), 21, "`employee` is a lane", "its elements");
}

/// Where a text is centred.
fn center(svg: &str, text: &str) -> f64 {
    let end = svg.find(&format!(">{text}</text>")).expect("the text is drawn");
    let start = svg[..end].rfind("x=\"").expect("a text has a position") + 3;
    svg[start..end].split('"').next().and_then(|x| x.parse().ok()).expect("a position is a number")
}

#[test]
fn a_label_stays_out_of_the_titles() {
    let source = "swimlane \"Payment\"
legend dashed \"Record only\"
lane customer icon person {
  step pay
  step notify title \"Notify the regional office\"
  store contract title \"Prepare the contract\"
  event refusal title \"Send a refusal to the applicant\"
}
lane legal {
  step check
  event settle title \"Pay\"
  step sign
}
pay ..> check \"within 2 months\"
pay -> settle \"no\"
pay ..> sign
check -> contract \"within 3 months\"
settle -> notify \"no\"
settle ..> refusal
";
    let svg = drawn(source, &Options::default()).svg;
    // The titles are centred in their band, which starts 48 from the edge. The label is about 130 wide.
    let titles_end = 2.0 * center(&svg, "Legal") - 48.0;
    assert!(center(&svg, "within 2 months") - 65.0 > titles_end);
}

#[test]
fn a_lock_keeps_the_composition() {
    let found = drawn(CLAIM, &Options::default());
    assert_eq!(found.svg, drawn(CLAIM, &Options::default()).svg, "the same source gives the same drawing");
    let options = Options { lock: found.lock, ..Options::default() };
    let kept = drawn(CLAIM, &options);
    assert!(kept.lock.is_none() && kept.svg == found.svg);
    assert!(drawn(&CLAIM.replace("Finance team", "Accounting"), &options).lock.is_none(), "wording is free");
    let moved = CLAIM.replace("  step correct\n", "").replace("lane manager {\n", "lane manager {\n  step correct\n");
    assert!(drawn(&moved, &options).lock.is_some(), "an element in another lane is another process");
}

const TITLES: [&str; 8] = [
    "Check",
    "Submit the request",
    "Prepare the contract",
    "Send a refusal to the applicant",
    "Pay",
    "Archive the documents",
    "Sign",
    "Notify the regional office",
];
const TEAMS: [&str; 5] = ["Customer", "Support desk", "Finance team", "Regional inspection office", "Legal"];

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

/// A process through one to five lanes, with branches, loops and parallel steps.
fn random_process(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let lanes = 1 + random.below(5);
    let count = lanes + 1 + random.below(8);
    let owners: Vec<usize> = (0..count).map(|node| if node < lanes { node } else { random.below(lanes) }).collect();
    let mut source = format!("swimlane \"Random {seed}\"\nlegend dashed \"Record only\"\n");
    for lane in 0..lanes {
        let icon = random.pick(&["", " icon person"]);
        let _ = writeln!(source, "lane team-{lane} title \"{}\"{icon} {{", random.pick(&TEAMS));
        for node in (0..count).filter(|&node| owners[node] == lane) {
            let role = random.pick(&["step", "step", "step", "decision", "event", "store"]);
            let _ = writeln!(source, "{role} n{node} title \"{}\"", random.pick(&TITLES));
        }
        source.push_str("}\n");
    }
    let mut links: std::collections::BTreeSet<_> = (1..count).map(|node| (random.below(node), node)).collect();
    for _ in 0..random.below(count / 2 + 1) {
        let (a, b) = (random.below(count), random.below(count));
        if a != b {
            links.insert((a, b));
        }
    }
    for (link, (a, b)) in links.into_iter().enumerate() {
        let arrow = if link == 0 { "..>" } else { random.pick(&["->", "->", "->", "..>"]) };
        let _ = writeln!(source, "n{a} {arrow} n{b} \"{}\"", random.pick(&["", "", "yes", "no", "within 2 months"]));
    }
    source
}

/// The compiler audits its own drawings, so a success means that nothing overlaps.
fn compile_seeds(seeds: Range<u64>) {
    let failures: Vec<String> = seeds
        .filter_map(|seed| {
            let source = random_process(seed);
            let error = compile(&source, Path::new("."), &Options::default()).err()?;
            Some(format!("{}\n{source}", error.render("random.trame", &source)))
        })
        .collect();
    assert!(failures.is_empty(), "{} processes failed\n{}", failures.len(), failures.join("\n"));
}

macro_rules! seeds {
    ($($name:ident $seeds:expr),* $(,)?) => {
        $(#[test] fn $name() { compile_seeds($seeds); })*
    };
}

seeds! {
    random_processes_0 0..8,
    random_processes_1 8..16,
    random_processes_2 16..24,
    random_processes_3 24..32,
}
