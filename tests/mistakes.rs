//! Sources as they are while someone writes them: cut, repeated, out of order. The compiler answers, and never panics.

mod common;

use std::path::Path;

use common::Random;
use trame::diagnostic::Severity;
use trame::editor::{Position, complete, occurrences, symbols};
use trame::{Diagnostic, check, diff};

fn examples() -> Vec<String> {
    let files = std::fs::read_dir("examples").unwrap().map(|entry| entry.unwrap().path());
    let mut sources: Vec<_> = files.filter(|path| path.extension().is_some_and(|e| e == "trame")).collect();
    sources.sort();
    sources.into_iter().map(|path| std::fs::read_to_string(path).unwrap()).collect()
}

/// Words, texts, numbers, signs and line breaks, in their order.
fn pieces(source: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let is_word = |c: char| c.is_alphanumeric() || "_-/.:".contains(c);
        let length = match first {
            '"' => rest[1..].find('"').map_or(rest.len(), |end| end + 2),
            _ if is_word(first) => rest.find(|c| !is_word(c)).unwrap_or(rest.len()),
            _ => first.len_utf8(),
        };
        pieces.push(&rest[..length]);
        rest = &rest[length..];
    }
    pieces
}

/// One to four mistakes: a piece that is missing, written twice, moved, or taken from another diagram.
fn damaged(source: &str, other: &str, random: &mut Random) -> String {
    const STRAY: [&str; 16] = [
        "{",
        "}",
        "[",
        "]",
        "\"",
        ":",
        ",",
        "->",
        "--",
        "..",
        "\\",
        "é",
        "\u{1F600}",
        "0",
        "99999999999999999999",
        "\r\n",
    ];
    let mut pieces = pieces(source);
    let others = self::pieces(other);
    for _ in 0..1 + random.below(4) {
        let at = random.below(pieces.len());
        match random.below(6) {
            0 => drop(pieces.remove(at)),
            1 => pieces.insert(at, pieces[at]),
            2 => {
                let to = random.below(pieces.len());
                pieces.swap(at, to);
            }
            3 => pieces.insert(at, random.pick(&others)),
            4 => pieces[at] = random.pick(&STRAY),
            _ => pieces.truncate(at.max(1)),
        }
        if pieces.is_empty() {
            break;
        }
    }
    pieces.concat()
}

/// A place that the editor can underline: it exists in the source.
#[track_caller]
fn assert_placed(diagnostic: &Diagnostic, source: &str) {
    if let Some(span) = diagnostic.span {
        let line = source.split('\n').nth(span.line - 1);
        let length = line.unwrap_or_else(|| panic!("line {} of\n{source}", span.line)).chars().count();
        assert!((1..=length + 1).contains(&span.column), "{diagnostic:?}\n{source}");
    }
    assert!(!diagnostic.message.is_empty());
    diagnostic.render("damaged.trame", source);
}

fn read(seeds: std::ops::Range<u64>) {
    let examples = examples();
    let mut refused = 0;
    let count = seeds.end - seeds.start;
    for seed in seeds {
        let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
        let example = &examples[random.below(examples.len())];
        let source = damaged(example, &examples[0], random);
        let found = check(&source, Path::new("."));
        found.iter().for_each(|diagnostic| assert_placed(diagnostic, &source));
        refused += u64::from(!found.is_empty());
        symbols(&source);
        let lines: Vec<&str> = source.split('\n').collect();
        for _ in 0..4 {
            let line = random.below(lines.len());
            let at = Position { line: line + 1, column: 1 + random.below(lines[line].chars().count() + 1) };
            let (start, _) = complete(&source, at);
            assert!((1..=at.column).contains(&start), "{at:?} {start}\n{source}");
            let names = occurrences(&source, at);
            assert!(names.is_empty() || names.iter().any(|name| name.span.line == at.line), "{at:?}\n{source}");
        }
    }
    assert!(refused > count / 2, "{refused} sources out of {count} are wrong enough to mean something");
}

#[test]
fn a_damaged_source_is_answered_0() {
    read(0..1500);
}

#[test]
fn a_damaged_source_is_answered_1() {
    read(1500..3000);
}

#[test]
fn a_source_can_stop_anywhere() {
    for source in examples() {
        let ends: Vec<usize> = source.char_indices().map(|(end, _)| end).step_by(7).collect();
        for end in ends {
            let written = &source[..end];
            check(written, Path::new(".")).iter().for_each(|diagnostic| assert_placed(diagnostic, written));
            let at = Position {
                line: written.matches('\n').count() + 1,
                column: written.rsplit('\n').next().unwrap().chars().count() + 1,
            };
            complete(written, at);
        }
    }
}

#[test]
fn damaged_versions_are_compared_or_refused() {
    let examples = examples();
    for seed in 0..600 {
        let random = &mut Random(u64::wrapping_mul(seed, 0x9E37_79B9) + 5);
        let example = &examples[random.below(examples.len())];
        let after = damaged(example, &examples[1], random);
        match diff(example, &after) {
            Ok(Some(difference)) => {
                let merged = check(&difference.source, Path::new("."));
                let refused = merged.iter().find(|found| found.severity == Severity::Error);
                assert!(refused.is_none(), "{refused:?}\n{after}\n{}", difference.source);
            }
            Ok(None) => {}
            Err((_, error)) => assert!(!error.message.is_empty()),
        }
    }
}

#[test]
fn blocks_have_a_limited_depth() {
    let deep = |open: &str, count: usize| format!("{}{}", format!("{open} {{\n").repeat(count), "}\n".repeat(count));
    for (header, open) in [("sequence \"T\"\nservice a\n", "opt \"x\""), ("architecture \"T\"\n", "group g")] {
        for count in [33, 40_000] {
            let source = format!("{header}{}", deep(open, count));
            let found = check(&source, Path::new("."));
            assert!(found[0].message.contains("inside 32 other blocks"), "{:?}", found[0]);
            assert_eq!(found[0].span.map(|span| span.line), Some(header.lines().count() + 33));
            symbols(&source);
        }
    }
}
