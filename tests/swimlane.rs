//! Swimlanes: the mistakes of the author, what the drawing guarantees, and random processes.

mod common;

use std::fmt::Write;
use std::ops::Range;
use std::path::Path;

use common::Random;
use trame::{Compiled, Options, compile, grid};

const CLAIM: &str = "swimlane \"Expense claim\"
lane employee {
  step submit
  step correct
}
lane manager {
  decision approve \"Within budget?\"
}
lane finance \"Finance team\" [icon: file] {
  step pay
  event paid \"Claim paid\"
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
    assert_error(&format!("{start}group g {{\nstep y\n}}"), 5, "not a statement", "`lane`");
    assert_error("swimlane \"T\"\nlane a {\ngroup g {\nstep x\n}\n}", 3, "not a statement", "`lane`");
    assert_error(&format!("{start}lane b {{\n}}"), 5, "the lane `b` is empty", "add an element");
    assert_error(&format!("{start}lane b {{\nstep y"), 5, "never closed", "}");
    assert_error(&format!("{start}}}"), 5, "nothing to close", "");
    assert_error("flowchart \"T\"\nlane a {\nstep x\n}", 2, "not a statement", "`swimlane`");
}

#[test]
fn a_lane_has_a_name_a_text_and_an_icon() {
    let lane = |header: &str| format!("swimlane \"T\"\n{header}\nstep x\n}}");
    assert_error(&lane("lane \"Finance team\" {"), 2, "the name of the lane", "`lane finance \"Finance team\"");
    assert_error("swimlane \"T\"\nlane finance\nstep x", 2, "expected `{`", "`lane finance \"Finance team\"");
    assert_error(&lane("lane finance [description: \"Paris\"] {"), 2, "not an option of `lane`", "`icon`");
    assert_error(&lane("lane finance [icon: databse] {"), 2, "unknown icon", "");
    drawn(&lane("lane lane {"), &Options::default());
    assert_error(&lane("lane x {"), 3, "declared twice", "own name");
    assert_error(&lane("lnae finance {"), 2, "not a statement", "`lane`");
}

#[test]
fn a_process_goes_one_way_from_step_to_step() {
    let start = "swimlane \"T\"\nlane a {\nstep x\n}\nlane b {\nstep y\n}\n";
    assert_error(&format!("{start}x <-> y"), 8, "goes one way", "`->`");
    assert_error(&format!("{start}x -> b"), 8, "`b` is a lane", "one of its elements");
    let curved = start.replace("\"T\"", "\"T\" [links: curved]");
    assert_error(&curved, 1, "`links` is not an option of `swimlane`", "`legend-dashed`");
    assert_error(&start.replace("lane b", "lane b [highlight]"), 5, "not an option of `lane`", "`icon`");
    assert_error("swimlane \"T\"\nlane a {\nservice x\n}", 3, "not a statement of `swimlane`", "`step`, `decision`");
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
  step request \"Request a return\"
  step ship \"Send the parcel\"
}
lane support {
  decision eligible \"Within 30 days?\"
  step decline \"Decline the return\"
  step label \"Issue the return label\"
}
lane warehouse {
  step receive \"Receive the parcel\"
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
            let _ = writeln!(source, "step {lane}{step} \"Check the documents\"");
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
    let source = "swimlane \"Payment\" [legend-dashed: \"Record only\"]
lane customer [icon: person] {
  step pay
  step notify \"Notify the regional office\"
  store contract \"Prepare the contract\"
  event refusal \"Send a refusal to the applicant\"
}
lane legal {
  step check
  event settle \"Pay\"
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

const PHASES: &str = "phase \"Approval\" { submit approve correct }\nphase \"Payment\" { pay paid }\n";

#[test]
fn a_phase_holds_elements() {
    let claim = |phases: &str| format!("{CLAIM}{phases}");
    assert_error(&claim("phase { pay }"), 18, "the title of the phase", "double quotes");
    assert_error(&claim("phase \"P\""), 18, "what the phase holds", "`phase \"P\" {");
    assert_error(&claim("phase \"P\" {\n}"), 18, "this phase is empty", "`phase \"P\" {");
    assert_error(&claim("phase \"P\" { pay, paid }"), 18, "a space is enough", "`phase \"P\" {");
    assert_error(&claim("phase \"P\" { aprove }"), 18, "`aprove` is not declared", "`approve`");
    assert_error(&claim("phase \"P\" { finance }"), 18, "`finance` is a lane", "the elements themselves");
    assert_error(&claim("phase \"P\" { pay pay }"), 18, "already in the phase \"P\"", "one of them");
    assert_error(&claim("phase \"P\" { pay }\nphase \"Q\" { pay }"), 19, "already in the phase \"P\"", "one of them");
    assert_error(&claim("phase \"P\" [highlight] { pay }"), 18, "not an option of `phase`", "takes no option");
    assert_error("swimlane \"T\"\nlane x {\nstep y\nphase \"P\" { y }\n}", 4, "goes across the lanes", "outside");
    assert_error("flowchart \"T\"\nstep a\nphase \"P\" { a }", 3, "not a statement", "`swimlane`");
    let delta = claim("phase \"P\" [added] { pay }").replace("\"Expense claim\"", "\"T\" [delta]");
    assert_error(&delta, 18, "does not change by itself", "steps");
}

#[test]
fn an_element_left_out_of_its_phase_is_a_warning() {
    let warnings = |phases: &str| drawn(&format!("{CLAIM}{phases}"), &Options::default()).warnings;
    assert!(warnings(PHASES).is_empty());
    let forgotten = warnings("phase \"Approval\" { submit approve }\nphase \"Payment\" { pay paid }");
    assert_eq!(forgotten.len(), 1);
    assert!(forgotten[0].message.contains("`correct` stands between elements of the phase \"Approval\""));
    assert!(warnings("phase \"Approval\" { submit approve correct }").is_empty(), "the end can stand outside");
}

#[test]
fn the_grid_of_the_author_keeps_the_phases() {
    let with = |rows: &str| format!("{CLAIM}{PHASES}grid {{\n{rows}\n}}");
    drawn(&with("submit . correct . .\n. approve . . .\n. . . pay paid"), &Options::default());
    assert_error(&with("submit . correct .\n. approve . .\n. . pay paid"), 20, "the phases are mixed", "columns");
    assert_error(&with("submit . .\n. approve .\ncorrect . pay\n. . paid"), 20, "the phases are mixed", "rows");
}

#[test]
fn a_lock_depends_on_the_phases() {
    let options = |lock: Option<String>| Options { lock, ..Options::default() };
    let plain = drawn(CLAIM, &Options::default()).lock;
    assert!(drawn(&format!("{CLAIM}{PHASES}"), &options(plain)).lock.is_some(), "phases move the elements");
    let found = drawn(&format!("{CLAIM}{PHASES}"), &Options::default());
    let kept = |phases: &str| drawn(&format!("{CLAIM}{phases}"), &options(found.lock.clone()));
    assert_eq!(kept(PHASES).svg, found.svg);
    assert!(kept(&PHASES.replace("Payment", "Transfer")).lock.is_none(), "wording is free");
    assert!(kept(&PHASES.replace("submit approve", "approve submit")).lock.is_none(), "so is the order of the names");
    assert!(kept(&PHASES.replace(" paid", "")).lock.is_some());
    let numbered = format!("{CLAIM}{PHASES}").replacen("claim\"", "claim\" [numbered]", 1);
    assert!(drawn(&numbered, &options(found.lock.clone())).lock.is_none(), "numbers move nothing");
}

/// The number on the corner of each step, which stands before its title in the drawing.
fn number_of(svg: &str, title: &str) -> Option<usize> {
    let texts: Vec<&str> = svg.split("<text ").skip(1).filter_map(|text| text.split(['>', '<']).nth(1)).collect();
    let at = texts.iter().position(|text| *text == title).expect("the title is drawn");
    // A number is painted once its step is.
    texts.get(at + 1).and_then(|text| text.parse().ok())
}

#[test]
fn the_steps_are_numbered_in_the_order_of_the_links() {
    let numbered = CLAIM.replacen("claim\"", "claim\" [numbered]", 1);
    let svg = drawn(&numbered, &Options::default()).svg;
    let numbers = ["Submit", "Pay", "Correct"].map(|title| number_of(&svg, title));
    assert_eq!(numbers, [Some(1), Some(2), Some(3)], "whatever their lane, and without the decision");
    let versions = numbered.replace("[numbered]", "[numbered, delta]").replace("step pay", "step pay [removed]");
    let versions = versions.replace("\"yes\"", "\"yes\" [removed]").replace("pay -> paid", "pay -> paid [removed]");
    let svg = drawn(&versions, &Options::default()).svg;
    assert_eq!([number_of(&svg, "Submit"), number_of(&svg, "Correct")], [Some(1), Some(2)]);
    assert_error("swimlane \"T\" [numbered]\nlane a {\nstore x\n}", 1, "no step to number", "remove");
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

/// A process through one to five lanes, with branches, loops and parallel steps.
fn random_process(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let lanes = 1 + random.below(5);
    let count = lanes + 1 + random.below(8);
    let owners: Vec<usize> = (0..count).map(|node| if node < lanes { node } else { random.below(lanes) }).collect();
    let mut source = format!("swimlane \"Random {seed}\" [legend-dashed: \"Record only\"]\n");
    for lane in 0..lanes {
        let icon = random.pick(&["", " [icon: person]"]);
        let _ = writeln!(source, "lane team-{lane} \"{}\"{icon} {{", random.pick(&TEAMS));
        for node in (0..count).filter(|&node| owners[node] == lane) {
            let role = random.pick(&["step", "step", "step", "decision", "event", "store"]);
            let _ = writeln!(source, "{role} n{node} \"{}\"", random.pick(&TITLES));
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
    let failures: Vec<String> = seeds.filter_map(|seed| common::drawn(&random_process(seed)).err()).collect();
    assert!(failures.is_empty(), "{} processes failed\n{}", failures.len(), failures.join("\n"));
}

/// A random process with numbers and one to three phases, then what each phase holds and what belongs to none. The
/// elements mostly follow each other in the order of their names, so that the phases make sense, except for one process
/// out of four.
fn random_phases(seed: u64) -> (String, Vec<Vec<String>>, Vec<Vec<String>>) {
    let random = &mut Random(seed.wrapping_mul(0x51_7CC1) + 7);
    let mut source = random_process(seed + 100);
    if source.contains("\nstep ") {
        source = source.replacen("[", "[numbered, ", 1);
    }
    let count = (0..).find(|node| !source.contains(&format!(" n{node} \""))).expect("a process ends");
    let mut order: Vec<String> = (0..count).map(|node| format!("n{node}")).collect();
    if seed % 4 == 3 {
        (1..count).for_each(|node| order.swap(node, random.below(node + 1)));
    }
    let size = count.div_ceil(1 + random.below(3));
    let (mut phases, mut free) = (Vec::new(), Vec::new());
    for nodes in order.chunks(size) {
        let (kept, left): (Vec<String>, Vec<String>) = nodes.iter().cloned().partition(|_| random.below(6) > 0);
        free.extend(left.into_iter().map(|node| vec![node]));
        if !kept.is_empty() {
            let title = ["Preparation", "Once for each regional office of the group", "Follow-up"][phases.len()];
            let _ = writeln!(source, "phase \"{title}\" {{ {} }}", kept.join(" "));
            phases.push(kept);
        }
    }
    (source, phases, free)
}

/// The brackets of the phases, as they start and end along the process.
fn brackets(svg: &str) -> Vec<(f64, f64)> {
    let numbers = |data: &str| -> Vec<f64> {
        data.split(|c: char| !c.is_ascii_digit() && c != '.').filter_map(|number| number.parse().ok()).collect()
    };
    let paths = svg.lines().filter(|line| line.starts_with("<path") && line.ends_with("stroke-width=\"2\"/>"));
    let data = paths.filter_map(|line| line.split('"').nth(1));
    // `M x y V bar H x V tip` above the lanes, `M x y H bar V y H tip` beside them.
    data.map(|data| {
        let ends = numbers(data);
        (if data.find('V') < data.find('H') { ends[0] } else { ends[1] }, ends[3])
    })
    .collect()
}

fn check_phases(seeds: Range<u64>) {
    for seed in seeds {
        let (source, phases, free) = random_phases(seed);
        let found = drawn(&source, &Options::default());
        let lock = found.lock.expect("a new composition");
        let cells = |elements: &[Vec<String>]| {
            let names: Vec<Vec<&str>> =
                elements.iter().map(|names| names.iter().map(String::as_str).collect()).collect();
            spans(&lock, &names.iter().map(Vec::as_slice).collect::<Vec<_>>())
        };
        let ((rows, columns), (free_rows, free_columns)) = (cells(&phases), cells(&free));
        let is_apart = |phases: &[Range<usize>], free: &[Range<usize>]| {
            in_order(phases) && phases.iter().all(|phase| free.iter().all(|node| !phase.contains(&node.start)))
        };
        assert!(is_apart(&columns, &free_columns) || is_apart(&rows, &free_rows), "phases are mixed\n{source}{lock}");
        let brackets = brackets(&found.svg);
        assert_eq!(brackets.len(), phases.len(), "{source}");
        assert!(brackets.iter().all(|(start, end)| start < end), "{brackets:?}\n{source}");
        assert!(brackets.windows(2).all(|pair| pair[0].1 + 20.0 <= pair[1].0), "{brackets:?}\n{source}");
        let kept = drawn(&source, &Options { lock: Some(lock), ..Options::default() });
        assert!(kept.lock.is_none() && kept.svg == found.svg, "the lock is ignored\n{source}");
    }
}

#[test]
fn random_phases_0() {
    check_phases(0..8);
}

#[test]
fn random_phases_1() {
    check_phases(8..16);
}

#[test]
fn random_phases_2() {
    check_phases(16..24);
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

/// The `transform` of each icon, in the order of the drawing.
fn icon_heights(svg: &str) -> Vec<String> {
    let place = |line: &str| line.split_once("translate(").map(|(_, rest)| rest.split(')').next().unwrap().to_owned());
    svg.lines().filter_map(place).map(|at| at.split([' ', ',']).next_back().unwrap().to_owned()).collect()
}

#[test]
fn the_titles_face_what_their_lanes_hold() {
    let drawing = drawn(CLAIM, &Options::default());
    let height = |text: &str| {
        let line = drawing.svg.lines().find(|line| line.ends_with(&format!(">{text}</text>"))).unwrap();
        line.split(" y=\"").nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap()
    };
    assert!((height("Employee") - height("Submit")).abs() < 2.0, "{}", drawing.svg);
    assert!((height("Manager") - height("Within budget?")).abs() < 2.0, "{}", drawing.svg);
}

#[test]
fn the_icons_of_the_lanes_are_on_one_line() {
    let source = std::fs::read_to_string("examples/recruitment.trame").unwrap();
    let heights = icon_heights(&drawn(&source, &Options::default()).svg);
    // The titles of the lanes are written after the elements.
    let titles = &heights[heights.len() - 3..];
    assert!(titles.iter().all(|height| *height == titles[0]), "{heights:?}");
}
