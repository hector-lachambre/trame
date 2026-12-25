//! The words that a drawing adds to those of its source, in the language that the source asks for.

use std::path::Path;

use trame::{Options, compile};

/// The texts of a drawing, one per line.
fn texts(source: &str) -> String {
    let compiled = compile(source, Path::new("."), &Options::default());
    let svg = compiled.unwrap_or_else(|error| panic!("{}", error.render("t", source))).svg;
    let text = |line: &str| Some(line.strip_prefix("<text")?.split_once('>')?.1.trim_end_matches("</text>").to_owned());
    svg.lines().filter_map(text).collect::<Vec<_>>().join("\n")
}

fn assert_holds(texts: &str, expected: &[&str]) {
    for word in expected {
        assert!(texts.lines().any(|text| text == *word), "`{word}` is not in:\n{texts}");
    }
}

const PLAN: &str = "task a \"Un\" [duration: 2w]\ntask b \"Deux\" [duration: 1w]\ntask c \"Trois\" [duration: 1w]\n\
                    a -> c\nb -> c";

#[test]
fn a_schedule_is_written_in_french() {
    let dated = texts(&format!("gantt \"T\" [language: fr, start: 2027-02-01]\n{PLAN}"));
    assert_holds(&dated, &["Chemin critique", "Avec marge", "Après", "1er au 12 févr.", "15 au 19 févr."]);
    let counted = texts(&format!("gantt \"T\" [language: fr]\n{PLAN}"));
    assert_holds(&counted, &["Semaines 1 à 2", "Semaine 3"]);
    let english = texts(&format!("gantt \"T\" [language: en]\n{PLAN}"));
    assert_holds(&english, &["Critical path", "With slack", "After", "Weeks 1 to 2", "Week 3"]);
}

#[test]
fn dates_are_written_in_french() {
    let dates = "event 2026-01 \"A\"\nperiod 2026-03..2026-08 \"B\"\nevent 2027-12-01 \"C\"\nperiod 2027-01-28..2027-02-03 \"D\"";
    let written = texts(&format!("timeline \"T\" [language: fr]\n{dates}"));
    assert_holds(
        &written,
        &["janv. 2026", "mars à août 2026", "1er déc. 2027", "28 janv. au 3 févr. 2027, 7 jours", "T1", "T2"],
    );
    let incident = "period 2027-03-01T08:05..2027-03-01T10:30 \"A\"\nevent 2027-04-01T09:00 \"B\"";
    let written = texts(&format!("timeline \"T\" [language: fr]\n{incident}"));
    assert_holds(&written, &["1er mars, 08:05 à 10:30", "&gt; 30 jours", "1er mars 2027"]);
}

#[test]
fn quantities_and_changes_are_written_in_french() {
    let flow = "sankey \"T\" [language: fr, unit: \"kWh\"]\nnode a\nnode b\na -> b 12450.5";
    assert_holds(&texts(flow), &["12\u{202F}450,5\u{A0}kWh"]);
    let delta = "architecture \"T\" [delta, language: fr]\nservice a [added]\nservice b [removed]\nservice c\n\
                 a -> c [added]\nb -> c [removed]";
    assert_holds(&texts(delta), &["Ajouté", "Supprimé"]);
}

/// A screen reader needs the language of every drawing, even where the compiler adds no word.
#[test]
fn every_kind_has_a_language() {
    let pages = std::fs::read_dir("docs/kinds").unwrap().map(|entry| entry.unwrap().path());
    let kinds = pages.map(|page| page.file_stem().unwrap().to_string_lossy().into_owned());
    let mut count = 0;
    for kind in kinds.filter(|kind| kind != "README") {
        let source = trame::starter(&kind).unwrap();
        // The title is the first text, and the options follow it.
        let title = source.match_indices('"').nth(1).unwrap().0 + 1;
        let (header, rest) = source.split_at(title);
        let source = match rest.strip_prefix(" [") {
            Some(others) => format!("{header} [language: fr, {others}"),
            None => format!("{header} [language: fr]{rest}"),
        };
        let errors = trame::check(&source, Path::new("."));
        assert!(errors.is_empty(), "{kind}: {errors:?}");
        count += 1;
    }
    assert!(count >= 16, "{count}");
    let svg = compile("flowchart \"T\" [language: fr]\nstep a", Path::new("."), &Options::default()).unwrap().svg;
    assert!(svg.lines().next().unwrap().contains(" lang=\"fr\""));
}

#[test]
fn an_unknown_language_is_refused() {
    let error = compile("timeline \"T\" [language: de]\nevent 2026 \"A\"", Path::new("."), &Options::default());
    let error = error.expect_err("there are two languages");
    assert!(error.message.contains("`language` cannot be `de`"), "{error:?}");
    assert!(error.help.unwrap_or_default().contains("`en`, `fr`"));
}
