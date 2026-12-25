//! Reads the finished drawings as a browser does, without any help from the compiler: every word can be read.

mod common;

use std::path::{Path, PathBuf};

use trame::{Options, compile};

fn sources(folder: &str) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let mut sources: Vec<PathBuf> = files.filter(|path| path.extension().is_some_and(|e| e == "trame")).collect();
    sources.sort();
    sources
}

fn check(theme: &str) {
    let mut found = Vec::new();
    for path in sources("examples") {
        let source = std::fs::read_to_string(&path).unwrap();
        let lock = std::fs::read_to_string(path.with_extension("trame.lock")).ok();
        let options = Options { theme: Some(theme.to_owned()), lock };
        let svg = compile(&source, Path::new("examples"), &options).unwrap().svg;
        let problems = common::unreadable(&svg, source.contains("delta"));
        found.extend(problems.into_iter().map(|problem| format!("{}: {problem}", path.display())));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_examples_can_be_read() {
    check("light");
}

#[test]
fn the_examples_can_be_read_in_the_dark() {
    check("dark");
}

/// The reader itself has to see what is wrong.
#[test]
fn an_unreadable_drawing_is_noticed() {
    let page = |content: &str| {
        let style = "font-family=\"Inter\" font-size=\"20\" font-weight=\"400\"";
        let content = content.replace("<text", &format!("<text {style}"));
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 200 100\" width=\"200\" height=\"100\">\
             <rect width=\"200\" height=\"100\" fill=\"#FFFFFF\"/>{content}</svg>"
        )
    };
    let word = "<text x=\"40\" y=\"50\" fill=\"#15253B\">orders</text>";
    let problems = |content: &str, is_comparison| common::unreadable(&page(content), is_comparison);
    assert_eq!(problems(word, false), Vec::<String>::new());

    let through = "<path d=\"M20 44L180 44\" stroke=\"#B4281E\" stroke-width=\"2\"/>";
    assert!(problems(&format!("{through}{word}"), false)[0].contains("behind"));
    assert!(problems(&format!("{through}{word}"), true).is_empty());
    let across = "<path d=\"M60 20L60 80\" stroke=\"#B4281E\" stroke-width=\"2\"/>";
    assert!(problems(&format!("{across}{word}"), true)[0].contains("behind"));

    assert!(problems(&word.replace("40", "160"), false)[0].contains("leaves the page"));
    assert!(problems(&format!("{word}{}", word.replace("50", "56")), false)[0].contains("touches"));
    assert!(problems(&word.replace("#15253B", "#9AA5B1"), false)[0].contains("contrast"));
}

/// The text of an icon goes under it, and moves nothing above.
#[test]
fn a_frame_starts_close_to_its_icons() {
    let top_of_the_icon = |description: &str| {
        let service = format!("service orders [icon: aws/lambda{description}]");
        let source =
            format!("aws \"T\"\nprivate-subnet app {{\n{service}\n}}\nservice files [icon: aws/s3]\norders -> files");
        let svg = compile(&source, Path::new("."), &Options::default()).unwrap().svg;
        let y = |start: &str| -> f64 {
            let (_, rest) = svg.split_once(start).unwrap();
            rest.split_once("y=\"").unwrap().1.split_once('"').unwrap().0.parse().unwrap()
        };
        y("<svg x=") - y("<rect x=")
    };
    let alone = top_of_the_icon("");
    assert!((40.0..=72.0).contains(&alone), "{alone}");
    assert_eq!(top_of_the_icon(", description: \"checks the stock, then writes the order\""), alone);
}

/// The label of a link that leaves a group stands outside of it, where it cannot be read as something the group holds.
#[test]
fn a_label_stands_out_of_the_groups_that_its_link_leaves() {
    let source = "architecture \"T\"\nservice repository\ngroup cluster {\nservice runner\ngroup preview {\nservice api\n}\n}\n\
                  repository -> runner \"job\"\npreview -> repository \"address\"\n\
                  grid {\nrepository repository\n. runner\napi .\n}";
    let svg = compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let (_, texts) = common::texts(&svg);
    let area = |content: &str| texts.iter().find(|text| text.content == content).unwrap().area;
    assert!(area("address").bottom() < area("Cluster").top());
    // The two labels are on one line, between the group and the service above it.
    assert!((area("address").bottom() - area("job").bottom()).abs() < 8.0);
}
