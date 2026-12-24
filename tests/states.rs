//! State machines: the errors, what the drawing guarantees, and random sources that must all compile.

use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use trame::{Diagnostic, Options, compile};

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

fn svg(source: &str) -> String {
    compile(source, Path::new("."), &Options::default()).unwrap_or_else(|error| panic!("{error:?}\n{source}")).svg
}

/// The statement stands on line 4, after two states.
fn assert_error(statement: &str, line: usize, message: &str, help: &str) {
    let source = format!("states \"T\"\nstate draft\nstate paid\n{statement}\n");
    let error = error(&source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

/// Discs are the only squares whose corners are fully round: solid for a start, a ring for an end.
fn discs(svg: &str) -> (usize, usize) {
    (svg.matches(r#"width="28" height="28" rx="14""#).count(), svg.matches(r#"rx="16.63" fill="none""#).count())
}

#[test]
fn a_transition_is_a_plain_arrow() {
    assert_error("draft ..> paid", 4, "a dashed link means nothing between states", "write `->`");
    assert_error("draft <-> paid", 4, "a transition goes one way", "one `->` line for each way");
    assert_error("[*] -> draft", 4, "a name never holds a bracket", "`start` or `end`");
    assert_error("draft -> paid : pay", 4, "unexpected character `:`", "between double quotes");
    assert_error("draft -> paid pay", 4, "a label is a text", "between double quotes");
}

#[test]
fn start_and_end_are_only_written_in_transitions() {
    assert_error("state start", 4, "`start` is already the initial state", "without declaring it");
    assert_error("state end", 4, "`end` is already the final state", "without declaring it");
    assert_error("start", 4, "only written in a transition", "`start -> draft`");
    assert_error("start -> draft\nhighlight start", 5, "cannot be highlighted", "highlight the one state");
}

#[test]
fn a_life_goes_from_its_start_to_its_end() {
    assert_error("draft -> start", 4, "nothing leads back to `start`", "name the state");
    assert_error("end -> draft", 4, "nothing comes after `end`", "name the state");
    assert_error("start -> end", 4, "no state between `start` and `end`", "`start -> draft`");
    assert_error("start -> draft\nstart -> paid", 5, "`start` already leads to a state", "keep one");
    assert_error("start -> draft, paid", 4, "`start` already leads to a state", "keep one");
}

#[test]
fn a_transition_to_itself_names_its_event() {
    assert_error("draft -> draft", 4, "says nothing without its event", "`draft -> draft \"add an item\"`");
    let group = "group review {\nstate a\n}\n";
    assert_error(&format!("{group}review -> review \"x\""), 7, "joins a group to itself", "one of the states");
}

#[test]
fn the_discs_of_a_group_stay_inside() {
    let help = "move this line after the `}` of `review`";
    assert_error("group review {\nstate a\nstart -> draft\n}", 6, "leaves `review`", help);
    assert_error("group review {\nstate a\ndraft -> end\n}", 6, "leaves `review`", help);
}

#[test]
fn only_states_belong_in_the_diagram() {
    assert_error("service api", 4, "`service` does not belong in `states`", "`state`");
    assert_error("state other icon browser", 4, "unknown field `icon`", "`description");
    assert_error("draft -> payd", 4, "`payd` is not declared", "did you mean `paid`");
}

#[test]
fn start_and_end_remain_names_elsewhere() {
    svg("flowchart \"T\"\nstep start\nstep end\nstart -> end\n");
}

#[test]
fn every_group_has_its_own_discs() {
    let source = "states \"T\"\nstate draft\ngroup review {\nstate a\nstart -> a\na -> end\n}\n\
                  start -> draft\ndraft -> review\nreview -> end\n";
    assert_eq!(discs(&svg(source)), (2, 2));
}

#[test]
fn many_ways_to_end_have_a_disc_each() {
    let ending = |count: usize| {
        let mut source = String::from("states \"T\"\nstate n0\nstart -> n0\n");
        for state in 1..=count {
            let _ = write!(source, "state n{state}\nn0 -> n{state}\nn{state} -> end\n");
        }
        discs(&svg(&source)).1
    };
    assert_eq!(ending(3), 1);
    assert_eq!(ending(4), 4);
}

#[test]
fn transitions_to_itself_are_all_drawn() {
    let svg = svg("states \"T\"\nstate draft\nstart -> draft\ndraft -> draft \"add an item\"\n\
                   draft -> draft \"remove an item\"\ndraft -> draft \"add a note\"\n");
    for label in ["add an item", "remove an item", "add a note"] {
        assert!(svg.contains(label), "{label}");
    }
}

#[test]
fn a_long_label_breaks_before_its_guard_and_its_action() {
    let svg = svg("states \"T\"\nstate a\nstate b\na -> b \"payment received [amount correct] / send the receipt\"\n");
    for line in [">payment received<", ">[amount correct]<", ">/ send the receipt<"] {
        assert!(svg.contains(line), "{line}");
    }
}

#[test]
fn the_same_source_gives_the_same_drawing() {
    let source = random_states(3);
    assert_eq!(svg(&source), svg(&source));
}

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

/// States of every size, some in a group with its own discs, transitions both ways, doubled, and to themselves.
fn random_states(seed: u64) -> String {
    const LABELS: [&str; 6] =
        ["", "cancel", "submit [form complete]", "payment received / send the receipt", "timeout", "retry"];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 2 + random.below(5);
    let grouped = if random.below(2) == 0 { 0 } else { 1 + random.below(count - 1) };
    let mut source = format!("states \"Random {seed}\"\n");
    if random.below(4) == 0 {
        source.push_str("links curved\n");
    }
    for state in 0..count {
        if grouped > 0 && state == 1 {
            source.push_str("group g title \"In progress\" {\nstart -> n1\n");
        }
        let description = random.pick(&["", "", "waits for the payment", "locked"]);
        let _ = writeln!(
            source,
            "state n{state} title \"{}\" description \"{description}\"",
            random.pick(&["Open", "Waiting for approval"])
        );
        for _ in 0..[0, 0, 0, 0, 1, 1, 2, 3][random.below(8)] {
            let _ = writeln!(source, "n{state} -> n{state} \"{}\"", LABELS[1 + random.below(5)]);
        }
        if grouped > 0 && state == grouped {
            if random.below(2) == 0 {
                let _ = writeln!(source, "n{state} -> end");
            }
            source.push_str("}\n");
        }
    }
    source.push_str("start -> n0\n");
    for state in 1..count {
        let _ = writeln!(source, "n{} -> n{state} \"{}\"", random.below(state), random.pick(&LABELS));
    }
    for _ in 0..random.below(count / 2 + 2) {
        let (a, b) = (random.below(count), random.below(count));
        if a != b {
            let _ = writeln!(source, "n{a} -> n{b} \"{}\"", random.pick(&LABELS));
        }
    }
    if grouped > 0 {
        let _ = writeln!(source, "g -> n0 \"{}\"", random.pick(&LABELS));
    }
    for state in (0..count).rev().take(random.below(6)) {
        let _ = writeln!(source, "n{state} -> end \"{}\"", random.pick(&["", "", "30 days elapsed"]));
    }
    source
}

#[test]
fn a_lock_survives_a_new_wording_and_not_a_new_transition() {
    let source =
        "states \"T\"\nstate a\nstart -> a\ngroup g {\nstate b\nstart -> b\nb -> end\n}\na -> g \"go\"\ng -> end";
    let with = |source: &str, lock: Option<String>| {
        compile(source, Path::new("."), &Options { lock, ..Options::default() }).unwrap()
    };
    let first = with(source, None);
    let kept = with(source, first.lock.clone());
    assert!(kept.lock.is_none());
    assert_eq!(kept.svg, first.svg);
    assert!(with(&source.replace("go", "submit"), first.lock.clone()).lock.is_none());
    assert!(with(&format!("{source}\ng -> a"), first.lock).lock.is_some());
}

#[test]
fn random_states_compile() {
    let next = AtomicU64::new(0);
    let check = || {
        std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|&seed| seed < 30))
            .filter_map(|seed| {
                let source = random_states(seed);
                let error = compile(&source, Path::new("."), &Options::default()).err()?;
                Some(format!("{}\n{source}", error.render("random.trame", &source)))
            })
            .collect::<Vec<_>>()
    };
    let failures: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4).map(|_| scope.spawn(check)).collect();
        workers.into_iter().flat_map(|worker| worker.join().expect("no source makes the compiler panic")).collect()
    });
    assert!(failures.is_empty(), "{} sources failed\n{}", failures.len(), failures.join("\n"));
}
