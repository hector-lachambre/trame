//! Sequence diagrams: asynchronous messages, replies and fragments.

mod common;

use std::fmt::Write;
use std::path::Path;

use trame::{Compiled, Options, compile};

const START: &str = "sequence \"T\"\nservice a\nservice b\n";

fn compiled(messages: &str) -> Compiled {
    compile(&format!("{START}{messages}"), Path::new("."), &Options::default()).unwrap_or_else(|e| panic!("{e:?}"))
}

fn assert_error(messages: &str, line: usize, message: &str, help: &str) {
    let source = format!("{START}{messages}");
    let error = compile(&source, Path::new("."), &Options::default()).expect_err("the source is wrong");
    // Lines are counted from the first message.
    assert_eq!(error.span.map(|span| span.line), Some(line + 3), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn mistakes_in_fragments_are_refused() {
    assert_error("alt {\na -> b\n}", 1, "expected the condition", "double quotes");
    assert_error("alt \"paid\"\na -> b", 1, "between braces", "alt \"");
    assert_error("alt \"[paid]\" {\na -> b\n}", 1, "brackets", "alone");
    assert_error("opt \"paid\" {\na -> b", 1, "never closed", "}");
    assert_error("opt \"paid\" {\n}", 1, "no message", "");
    assert_error("alt \"paid\" {\na -> b\n} else {\n}", 3, "no message", "");
    assert_error("alt \"paid\" {\n} else {\na -> b\n}", 1, "no message", "");
    assert_error("loop \"twice\" {\na -> b\n} else {\nb -> a\n}", 3, "cases of an `alt`", "");
    assert_error("else \"late\" {\na -> b\n}", 1, "not a statement", "first case of an `alt`");
    assert_error("alt \"paid\" {\na -> b\nelse\nb -> a\n}", 3, "not a statement", "} else");
    assert_error("a -> b\n}", 2, "nothing to close", "");
}

#[test]
fn a_section_holds_its_messages() {
    assert_error("section \"Next\"\na -> b", 1, "between braces", "section \"Next\" {");
    assert_error("section \"Next\" {\n}", 1, "is empty", "");
    assert_error("section \"Next\" {\na -> b\n}\nb ..> a", 4, "outside of it", "in a section of its own");
    assert_error("opt \"paid\" {\nsection \"Next\" {\na -> b\n}\n}", 2, "cannot start here", "close");
    let svg = compiled("a -> b\nsection \"Next\" {\nb -> a\n}\nsection \"Last\" {\na -> b\n}").svg;
    assert!(svg.contains(">Next<") && svg.contains(">Last<"));
}

#[test]
fn messages_go_one_way() {
    assert_error("a <-> b", 1, "one way", "`..>`");
    let error = compile("architecture \"T\"\nservice a\nservice b\na ->> b", Path::new("."), &Options::default());
    assert!(error.unwrap_err().message.contains("only exists in a sequence"));
    let error = compile("flowchart \"T\"\nopt \"x\" {\nstep a\n}", Path::new("."), &Options::default());
    assert!(error.unwrap_err().help.unwrap().contains("`sequence`"));
}

#[test]
fn a_reply_answers_a_call() {
    let warnings = |messages: &str| compiled(messages).warnings.len();
    assert_eq!(warnings("a -> b\nb ..> a"), 0);
    assert_eq!(warnings("b ..> a"), 1);
    assert_eq!(warnings("a -> b\nb ..> a\nb ..> a"), 1);
    assert_eq!(warnings("a ->> b\nb ..> a"), 1, "an asynchronous message waits for no answer");
    assert_eq!(warnings("a ->> b\nb ->> a"), 0);
    // Each case answers the same call, and nothing is left to answer after them.
    let cases = "a -> b\nalt \"found\" {\nb ..> a\n} else {\nb ..> a\n}";
    assert_eq!(warnings(cases), 0);
    assert_eq!(warnings(&format!("{cases}\nb ..> a")), 1);
    // The messages of an `opt` may never be sent.
    assert_eq!(warnings("a -> b\nopt \"late\" {\nb ..> a\n}\nb ..> a"), 0);
}

#[test]
fn messages_are_numbered_in_fragments_too() {
    let source = |options: &str| {
        format!(
            "sequence \"T\" [{options}]\nservice a\nservice b\na -> b \"ask\"\nloop \"until it works\" {{\na -> a\n}}\nalt \"x\" {{\n\
             b ..> a \"yes\"\n}} else {{\nb ..> a \"no\"\n}}"
        )
    };
    let count = |options: &str, text: &str| {
        let svg = compile(&source(options), Path::new("."), &Options::default()).unwrap().svg;
        svg.matches(&format!(">{text}</text>")).count()
    };
    for number in ["1", "2", "3", "4"] {
        assert_eq!((count("numbered", number), count("subtitle: \"S\"", number)), (1, 0));
    }
    assert_eq!(count("numbered", "5"), 0);
}

#[test]
fn fragments_show_their_condition() {
    let svg = compiled("alt \"paid\" {\na -> b\n} else {\na ->> b\n}").svg;
    for text in [">alt<", ">[paid]<", ">[else]<"] {
        assert!(svg.contains(text), "{text} is missing");
    }
}

#[test]
fn random_sequences() {
    let mut random = common::Random(11);
    let mut below = |bound: usize| random.below(bound);
    for seed in 0..200 {
        let lanes = 1 + below(9);
        let mut source = format!("sequence \"Random {seed}\"\n");
        (0..lanes).for_each(|lane| writeln!(source, "service n{lane} \"Participant {lane}\"").unwrap());
        let (mut open, mut in_section) = (Vec::new(), false);
        for _ in 0..2 + below(20) {
            match below(8) {
                0 if open.len() < 4 => {
                    let operator = ["alt", "opt", "loop"][below(3)];
                    writeln!(source, "{operator} \"the first condition that holds\" {{").unwrap();
                    open.push(operator);
                }
                1 if open.last() == Some(&"alt") => source.push_str("} else \"another one\" {\n"),
                2 if !open.is_empty() => {
                    source.push_str("}\n");
                    open.pop();
                    continue;
                }
                3 if open.is_empty() => {
                    source.push_str(if in_section { "}\nsection \"Next\" {\n" } else { "section \"Next\" {\n" });
                    in_section = true;
                }
                _ => {}
            }
            let arrow = ["->", "..>", "->>"][below(3)];
            let label = ["", "status", "a message long enough to need a second line in a dense drawing"][below(3)];
            writeln!(source, "n{} {arrow} n{} \"{label}\"", below(lanes), below(lanes)).unwrap();
        }
        (0..open.len() + usize::from(in_section)).for_each(|_| source.push_str("}\n"));
        common::drawn(&source).unwrap_or_else(|problem| panic!("{problem}"));
    }
}

#[test]
fn a_call_to_itself_stays_on_the_page() {
    let label = "a message long enough to need a second line in a dense drawing";
    let alone = format!("sequence \"T\"\nservice api\napi -> api \"{label}\"");
    common::drawn(&alone).unwrap_or_else(|problem| panic!("{problem}"));
    // The last participant of a crowded exchange calls itself on the left, where its neighbour stands.
    let lanes: Vec<String> = (0..9).map(|lane| format!("service n{lane} \"Participant {lane}\"")).collect();
    let crowded = common::drawn(&format!("sequence \"T\"\n{}\nn8 -> n8 \"{label}\"", lanes.join("\n"))).unwrap();
    let (_, texts) = common::texts(&crowded);
    let neighbour = texts.iter().find(|text| text.content == "Participant 7").unwrap().area;
    let message = texts.iter().filter(|text| label.contains(&text.content)).map(|text| text.area.left());
    let middle = f32::midpoint(neighbour.left(), neighbour.right());
    assert!(message.fold(f32::MAX, f32::min) > middle, "the message covers the lifeline of its neighbour");
}

#[test]
fn the_loops_of_a_participant_have_one_width() {
    let messages = "a -> b \"ask\"\nb -> b \"wait\"\nb -> b \"count the archives\"\nb ..> a \"answer\"";
    let (_, texts) = common::texts(&compiled(messages).svg);
    let middle = |content: &str| {
        let area = texts.iter().find(|text| text.content == content).expect("the message is drawn").area;
        f32::midpoint(area.left(), area.right())
    };
    // Each text is in the middle of its loop, and both loops start on the same lifeline.
    assert!((middle("wait") - middle("count the archives")).abs() < 2.0);
}

#[test]
fn a_section_far_from_the_names_repeats_them() {
    let names = |messages: usize| {
        let before = "a -> b \"ask\"\n".repeat(messages);
        let svg = compiled(&format!("{before}section \"Next\" {{\na -> b \"ask\"\n}}")).svg;
        let (_, texts) = common::texts(&svg);
        let places = ["A", "B"].map(|name| texts.iter().filter(|text| text.content == name).count());
        assert_eq!(places[0], places[1]);
        places[0]
    };
    assert_eq!([1, 3, 12].map(names), [1, 1, 2]);
}

/// A participant takes part in the whole exchange, and its lifeline says so.
#[test]
fn a_lifeline_goes_through_the_sections() {
    let svg = compiled("a -> b\nsection \"Next\" {\nb -> a\n}").svg;
    let last = svg.lines().rfind(|line| line.contains("v5M")).expect("a lifeline is drawn");
    let dashes: Vec<f64> =
        last.split('M').skip(1).map(|dash| dash.split([' ', 'v']).nth(1).unwrap().parse().unwrap()).collect();
    assert!(dashes.windows(2).all(|pair| pair[1] - pair[0] == 12.0), "{dashes:?}");
}
