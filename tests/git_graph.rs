//! Git graphs: the mistakes of the author, and drawings where nothing touches a text.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn};
use rustybuzz::{Face, UnicodeBuffer};
use trame::{Diagnostic, Options, compile, grid};

const START: &str = "git-graph \"T\"\nbranch main\ncommit main\n";
const DEVELOP: &str = "git-graph \"T\"\nbranch main\ncommit main\nbranch develop [from: main]\ncommit develop\n";

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

fn assert_error(source: &str, line: usize, message: &str, help: &str) {
    let error = error(source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

fn svg(source: &str) -> String {
    compile(source, Path::new("."), &Options::default()).unwrap_or_else(|e| panic!("{}", e.render("t", source))).svg
}

#[test]
fn a_branch_is_created_before_it_is_used() {
    assert_error(&format!("{START}commit develop"), 4, "no branch `develop` yet", "`branch develop [from: main]`");
    assert_error(&format!("{START}commit mian"), 4, "no branch `mian` yet", "`main`");
    assert_error(&format!("{START}branch a [from: develop]"), 4, "no branch `develop`", "create it");
    assert_error("git-graph \"T\"\ncommit main", 2, "no branch `main` yet", "`branch main`");
    assert_error(&format!("{START}branch develop"), 4, "where `develop` starts", "`branch develop [from: main]`");
    assert_error(&format!("{START}branch main [from: main]"), 4, "created twice", "own name");
}

#[test]
fn a_branch_has_commits() {
    let late = "git-graph \"T\"\nbranch main\nbranch develop [from: main]";
    assert_error(late, 3, "`main` has no commit", "`commit main`");
    let unused = format!("{START}branch develop [from: main]\n");
    assert_error(&unused, 4, "`develop` has no commit", "remove the branch");
    assert_error(&format!("{unused}branch search [from: develop]"), 5, "no commit of its own", "name `main`");
    assert_error(&format!("{unused}develop -> main"), 5, "no commit of its own", "`commit develop`");
    assert!(error("git-graph \"T\"").message.contains("no branch"));
}

#[test]
fn a_merge_brings_something() {
    assert_error(&format!("{DEVELOP}develop -> develop"), 6, "into itself", "another branch");
    let merge = "develop -> main\n";
    assert_error(&format!("{DEVELOP}{merge}{merge}"), 7, "nothing new for `main`", "remove it");
    assert_error(&format!("{DEVELOP}main -> develop"), 6, "nothing new for `develop`", "commit on `main`");
    // What came through a third branch counts too.
    let through = "branch next [from: main]\ncommit next\ndevelop -> next\nnext -> main\n";
    assert_error(&format!("{DEVELOP}{through}{merge}"), 10, "nothing new for `main`", "");
    assert_error(&format!("{DEVELOP}develop ..> main"), 6, "a merge is written `->`", "`develop -> main`");
    assert_error(&format!("{DEVELOP}merge develop into main"), 6, "not a statement", "`develop -> main`");
}

#[test]
fn a_real_name_goes_in_the_text() {
    let help = "`branch feature-search \"feature/search\"`";
    assert_error(&format!("{START}branch feature/search [from: main]"), 4, "not a valid name", help);
    let help = "`branch release-1-2 \"release-1.2\"`";
    assert_error(&format!("{START}branch release-1.2 [from: main]"), 4, "`release-1.2` is not", help);
    let declared = format!("{START}branch feature-search \"feature/search\" [from: main]\n");
    assert_error(&format!("{declared}commit feature/search"), 5, "no branch", "`feature-search`");
    assert!(svg(&format!("{declared}commit feature-search")).contains(">feature/search<"));
    // A word of the language is a name like any other.
    svg(&format!("{START}branch commit [from: main]\ncommit commit\ncommit -> main"));
}

#[test]
fn a_commit_has_a_message_and_a_tag() {
    assert_error(&format!("{START}commit \"Fix\""), 4, "expected the branch", "`commit main");
    assert_error(&format!("{START}commit main [tag: \"1\"] \"Fix\""), 4, "comes before the options", "");
    assert_error(&format!("{START}commit main [tag: 1.0]"), 4, "is a text", "double quotes");
    assert_error(&format!("{START}commit main [tag: \"\"]"), 4, "the tag is empty", "remove");
    let twice = format!("{START}commit main [tag: \"1\"]\ncommit main [tag: \"1\"]");
    assert_error(&twice, 5, "given twice", "single commit");
    assert_error(&format!("{START}commit main [as: \"1\"]"), 4, "`as` is not an option of `commit`", "tag");
    assert_error(&format!("{START}commit main \"漢\""), 4, "font has no", "");
}

#[test]
fn other_kinds_and_git_commands_are_explained() {
    assert_error(&format!("{START}checkout main"), 4, "not a statement", "names its own");
    assert_error(&format!("{START}commt main"), 4, "not a statement", "`commit`");
    assert_error(&format!("{START}service api"), 4, "not a statement", "`branch`, `commit`");
    assert_error(&format!("{START}grid {{\nmain\n}}"), 4, "not a statement", "left to right");
    let legend = START.replace("\"T\"", "\"T\" [legend-highlight: \"Production\"]");
    assert_error(&legend, 1, "never uses", "remove");
    assert_error("architecture \"T\"\nservice a\ncommit main", 3, "not a statement", "`git-graph`");
    assert!(grid(START, &Options::default()).unwrap_err().message.contains("no grid"));
}

#[test]
fn a_history_needs_no_lock() {
    assert!(compile(DEVELOP, Path::new("."), &Options::default()).unwrap().lock.is_none());
}

#[test]
fn only_the_highlighted_branch_has_the_accent() {
    const ACCENT: &str = "#244EDD";
    assert!(!svg(DEVELOP).contains(ACCENT));
    // Its line, its name and its commit.
    let highlighted = DEVELOP.replace("[from", "[highlight, from");
    assert_eq!(svg(&format!("{highlighted}commit develop \"Start\"\n")).matches(ACCENT).count(), 3);
}

/// A valid history of up to 30 commits. Merges go in every direction.
fn random_history(seed: u64) -> String {
    const MESSAGES: [&str; 6] =
        ["", "", "Fix the login", "Release", "Keep the cart of the visitor between two visits", "Update dependencies"];
    const TITLES: [&str; 5] = ["develop", "feature/search", "hotfix/expired-token", "release/2.4", "ci"];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 2 + random.below(29);
    let mut source = format!("git-graph \"Random {seed}\"\nbranch b0 \"main\"\ncommit b0 \"Start\"\n");
    // The commits that each branch holds: a merge has to bring a new one.
    let mut held = vec![BTreeSet::from([0])];
    for commit in 1..count {
        let extra = match random.below(4) {
            0 => format!("\"{}\" [tag: \"{commit}.0.0\"]", random.pick(&MESSAGES)),
            _ => format!("\"{}\"", random.pick(&MESSAGES)),
        };
        let branches = held.len();
        let branch = random.below(branches);
        let other = random.below(branches);
        match random.below(5) {
            0 | 1 if branches < 8 => {
                let title = random.pick(&TITLES);
                let _ =
                    writeln!(source, "branch b{branches} \"{title}\" [from: b{branch}]\ncommit b{branches} {extra}");
                held.push(held[branch].clone());
                held[branches].insert(commit);
            }
            2 | 3 if !held[other].is_subset(&held[branch]) => {
                let _ = writeln!(source, "b{other} -> b{branch} {extra}");
                let brought = held[other].clone();
                held[branch].extend(brought);
                held[branch].insert(commit);
            }
            _ => {
                let _ = writeln!(source, "commit b{branch} {extra}");
                held[branch].insert(commit);
            }
        }
    }
    source
}

#[derive(Debug, Clone, Copy)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Area {
    fn overlaps(self, other: Area) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }
}

fn attribute<'a>(element: &'a str, name: &str) -> &'a str {
    let start = element.find(&format!(" {name}=\"")).map_or(element.len(), |at| at + name.len() + 3);
    element[start..].split('"').next().unwrap_or_default()
}

fn number(element: &str, name: &str) -> f64 {
    attribute(element, name).parse().unwrap_or_default()
}

/// The boxes around the pieces of a line, its curves cut in short chords.
fn pieces(path: &str) -> Vec<Area> {
    let spaced: String =
        path.chars().flat_map(|c| if c.is_ascii_uppercase() { vec![' ', c, ' '] } else { vec![c] }).collect();
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let value = |at: usize| words[at].parse::<f64>().unwrap();
    let mut points = vec![(value(1), value(2))];
    let mut at = 3;
    while at < words.len() {
        let (x, y) = points[points.len() - 1];
        match words[at] {
            "H" => points.push((value(at + 1), y)),
            "V" => points.push((x, value(at + 1))),
            "C" => {
                let [(ax, ay), (bx, by), (end_x, end_y)] =
                    [1, 3, 5].map(|offset| (value(at + offset), value(at + offset + 1)));
                points.extend((1..=24).map(|i| {
                    let t = f64::from(i) / 24.0;
                    let u = 1.0 - t;
                    let mix = |p: f64, a: f64, b: f64, q: f64| {
                        u * u * u * p + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * q
                    };
                    (mix(x, ax, bx, end_x), mix(y, ay, by, end_y))
                }));
            }
            other => panic!("unknown command {other} in {path}"),
        }
        at += if words[at] == "C" { 7 } else { 2 };
    }
    let half = 1.5;
    let piece = |pair: &[(f64, f64)]| Area {
        left: pair[0].0.min(pair[1].0) - half,
        top: pair[0].1.min(pair[1].1) - half,
        right: pair[0].0.max(pair[1].0) + half,
        bottom: pair[0].1.max(pair[1].1) + half,
    };
    points.windows(2).map(piece).collect()
}

/// Reads the drawing again, without the compiler: no text touches a line, a commit, a tag or another text,
/// and everything stays on the canvas.
fn audit(svg: &str) -> Result<(), String> {
    let fonts =
        ["Regular", "Medium", "SemiBold"].map(|name| std::fs::read(format!("assets/fonts/Inter-{name}.ttf")).unwrap());
    let faces = [0, 1, 2].map(|index| Face::from_slice(&fonts[index], 0).unwrap());
    let (mut texts, mut marks) = (Vec::new(), Vec::new());
    for element in svg.lines().filter(|line| line.contains(" x=\"") || line.starts_with("<path")) {
        if element.starts_with("<text") {
            let content = element.split_once('>').unwrap().1.trim_end_matches("</text>");
            let face = &faces[(number(element, "font-weight") as usize - 400) / 100];
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(content);
            let advance: i32 = rustybuzz::shape(face, &[], buffer).glyph_positions().iter().map(|p| p.x_advance).sum();
            let size = number(element, "font-size");
            let width = f64::from(advance) * size / f64::from(face.units_per_em());
            let (x, y) = (number(element, "x"), number(element, "y"));
            texts.push((
                content.to_owned(),
                Area { left: x, top: y - 0.74 * size, right: x + width, bottom: y + 0.2 * size },
            ));
        } else if element.starts_with("<rect") {
            let (left, top) = (number(element, "x"), number(element, "y"));
            let area =
                Area { left, top, right: left + number(element, "width"), bottom: top + number(element, "height") };
            // The rest is the space between a commit and its line.
            if [13.0, 16.0].contains(&(area.right - area.left)) {
                marks.push(area);
            }
        } else if !element.contains("butt") {
            marks.extend(pieces(attribute(element, "d")));
        }
    }
    let (width, height) = (number(svg, "width"), number(svg, "height"));
    for (index, (text, area)) in texts.iter().enumerate() {
        if area.left < 47.0 || area.right > width - 47.0 || area.bottom > height - 24.0 {
            return Err(format!("{text} leaves the canvas: {area:?}"));
        }
        if let Some((other, _)) = texts[..index].iter().find(|(_, other)| other.overlaps(*area)) {
            return Err(format!("{text} touches {other}: {area:?}"));
        }
        if let Some(mark) = marks.iter().find(|mark| mark.overlaps(*area)) {
            return Err(format!("a line or a commit runs over {text}: {area:?} {mark:?}"));
        }
    }
    Ok(())
}

#[test]
fn nothing_touches_a_text() {
    let mut commits = 0;
    for seed in 0..80 {
        let source = random_history(seed);
        audit(&drawn(&source).unwrap()).unwrap_or_else(|problem| panic!("{problem}\n{source}"));
        commits += source.matches("commit ").count() + source.matches("->").count();
    }
    assert!(commits > 500, "the histories are long enough to mean something");
}

/// A page is 1200 pixels wide, and its smallest text has at least 11 of them.
#[test]
fn thirty_commits_stay_readable() {
    let messages = ["Add the login page", "Fix the date format", "Upgrade the runtime", "Cache the prices"];
    let commits: Vec<String> = (0..30).map(|i| format!("commit main \"{}\"", messages[i % 4])).collect();
    let on_one_branch = svg(&format!("git-graph \"T\"\nbranch main\n{}", commits.join("\n")));
    audit(&on_one_branch).unwrap();
    let sizes = on_one_branch.lines().filter(|line| line.starts_with("<text")).map(|text| number(text, "font-size"));
    let smallest = sizes.fold(f64::MAX, f64::min) * 1200.0 / number(&on_one_branch, "width");
    assert!(smallest >= 11.0, "{smallest}");
}

/// So has a real history, whose branches have long names: 12 pixels for its messages.
#[test]
fn a_long_history_does_not_waste_its_width() {
    let history = svg(&std::fs::read_to_string("examples/mobile-releases.trame").unwrap());
    let message = history.lines().find(|line| line.ends_with(">Release</text>")).unwrap();
    let size = number(message, "font-size") * 1200.0 / number(&history, "width");
    assert!(size >= 12.0, "{size}");
}

/// The name of a branch is at the height of its line, at one end of its dashes, or just above the start of the line.
#[test]
fn a_name_leads_to_its_line() {
    let fork = "git-graph \"T\"\nbranch main\ncommit main\nbranch support [from: main]\nbranch search [from: main]\n\
                commit search\ncommit search\ncommit support\nbranch fix [from: support]\ncommit fix\nfix -> support\n\
                fix -> main\nsearch -> main";
    for source in (0..80).map(random_history).chain([fork.to_owned()]) {
        let svg = drawn(&source).unwrap();
        let (lines, dashes) = (lines(&svg), strokes(&svg, "1.5"));
        let titles: Vec<&str> =
            source.lines().filter_map(|line| line.strip_prefix("branch ")?.split('"').nth(1)).collect();
        let is_name = |line: &&str| {
            let content = line.split_once('>').map_or("", |(_, rest)| rest.trim_end_matches("</text>"));
            line.starts_with("<text") && titles.contains(&content)
        };
        for name in svg.lines().filter(is_name) {
            let (x, y) = (number(name, "x"), number(name, "y"));
            let is_beside = dashes.iter().any(|&(height, from, to)| {
                // Its dashes start after it, or stop before it.
                (y - height - 6.0).abs() < 3.0
                    && (from > x || (x - to - 10.0).abs() < 1.0)
                    && lines.iter().any(|&(line, start, end)| {
                        line == height && ((start - to).abs() < 60.0 || (from - end).abs() < 60.0)
                    })
            });
            let is_above = lines.iter().any(|&(line, start, _)| (12.0..24.0).contains(&(line - y)) && start == x);
            assert!(is_beside || is_above, "{name}\n{source}");
        }
    }
}

/// The horizontal strokes of this width: their height, and where they start and stop.
fn strokes(svg: &str, width: &str) -> Vec<(f64, f64, f64)> {
    let line = |element: &str| {
        let (x, rest) = attribute(element, "d").strip_prefix('M')?.split_once(' ')?;
        let (y, end) = rest.split_once('H')?;
        Some((y.parse().ok()?, x.parse().ok()?, end.parse().ok()?))
    };
    let is_drawn = |element: &&str| element.starts_with("<path") && attribute(element, "stroke-width") == width;
    svg.lines().filter(is_drawn).filter_map(line).collect()
}

/// The line of each branch, with the dashes that are a part of it.
fn lines(svg: &str) -> Vec<(f64, f64, f64)> {
    let mut lines: Vec<(f64, f64, f64)> = Vec::new();
    for (y, start, end) in strokes(svg, "3") {
        match lines.last_mut() {
            Some(last) if last.0 == y && last.2 == start => last.2 = end,
            _ => lines.push((y, start, end)),
        }
    }
    lines
}

/// A line is taken again once its branch is over, never before, and none is left empty.
#[test]
fn branches_share_the_lines_without_meeting() {
    let mut shared = 0;
    for seed in 0..150 {
        // Without any text on the commits, all the lines are at the same distance.
        let is_text = |line: &str| line.starts_with("git-graph") || line.starts_with("branch");
        let bare =
            |line: &str| if is_text(line) { line.to_owned() } else { line.split(" \"").next().unwrap().to_owned() };
        let source = random_history(seed).lines().map(bare).collect::<Vec<_>>().join("\n");
        let mut lines = lines(&drawn(&source).unwrap());
        lines.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut gaps = Vec::new();
        for pair in lines.windows(2) {
            if pair[0].0 == pair[1].0 {
                shared += 1;
                assert!(pair[0].2 < pair[1].1, "two branches meet: {pair:?}\n{source}");
            } else {
                gaps.push(pair[1].0 - pair[0].0);
            }
        }
        let (least, most) = gaps.iter().fold((f64::MAX, 0.0), |(a, b), &gap| (f64::min(a, gap), f64::max(b, gap)));
        // A name over its line takes a little more room.
        assert!(most <= 1.3 * least, "a line is left empty: {lines:?}\n{source}");
    }
    assert!(shared > 8, "{shared}");
}
