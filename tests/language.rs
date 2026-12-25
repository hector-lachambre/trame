//! What the author sees: errors that point at the right place, and stable results.

use std::path::Path;

use trame::{Compiled, Diagnostic, Options, compile, grid};

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err("the source is wrong")
}

fn assert_error(source: &str, line: usize, message: &str, help: &str) {
    let error = error(source);
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

#[test]
fn a_typo_is_suggested() {
    let start = "architecture \"T\"\n";
    assert_error(&format!("{start}service gateway\ngatway -> gateway"), 3, "`gatway` is not declared", "`gateway`");
    assert_error(&format!("{start}servise api"), 2, "`servise` is not a statement", "`service`");
    assert_error(&format!("{start}service api [icno: browser]"), 2, "`icno` is not an option of `service`", "`icon`");
    assert_error(&format!("{start}service api [icon: browzer]"), 2, "unknown icon", "`icon: browser`");
    assert_error(&format!("{start}service api [icon: aws/lamda]"), 2, "unknown icon", "aws/lambda");
    assert_error(&format!("{start}service api [icon: aws/quicksight]"), 2, "unknown icon", "`icon: aws/quick`");
    for (word, icon) in [("database", "store"), ("users", "people"), ("email", "mail"), ("settings", "service")] {
        let source = format!("{start}service api [icon: {word}]");
        assert_error(&source, 2, "unknown icon", &format!("did you mean `icon: {icon}`?"));
    }
    let taken = "aws \"T\"\ngroup a [icon: mail] {\n  service b [icon: aws/lambda]\n}";
    assert_error(taken, 2, "`icon` is not an option of `group`", "`group` takes no option");
    assert_error("architecture \"T\" [subtitel: \"S\"]", 1, "`subtitel` is not an option", "`subtitle`");
}

#[test]
fn the_words_of_other_tools_lead_to_the_right_ones() {
    let kinds = [
        ("graph TD", "`flowchart`"),
        ("erDiagram", "`entities`"),
        ("stateDiagram-v2", "`states`"),
        ("sequenceDiagram", "`sequence`"),
        ("gitGraph", "`git-graph`"),
        ("state \"T\"", "`states`"),
        ("flowchrt \"T\"", "`flowchart`"),
    ];
    for (source, help) in kinds {
        assert_error(source, 1, "is not a kind of diagram", help);
    }
    let statements = [
        ("architecture", "database orders", "write `store`"),
        ("architecture", "subgraph platform", "write `group`"),
        ("flowchart", "process pay", "write `step`"),
        ("flowchart", "start request", "write `event`"),
        ("flowchart", "end closed", "write `event`"),
        ("entities", "table orders", "write `entity`"),
        ("aws", "database orders", "`service orders [icon: aws/dynamodb]`"),
        ("gantt", "title Roadmap", "`gantt \"…\"`"),
        // Nothing here says the same: the message lists what this kind has.
        ("states", "database orders", "`state`"),
    ];
    for (kind, line, help) in statements {
        assert_error(&format!("{kind} \"T\"\n{line}"), 2, "is not a statement", help);
    }
}

/// Those of UML and of data models. None of them can be read as something else.
#[test]
fn the_arrows_of_other_tools_lead_to_the_right_words() {
    let classes = |link: &str| format!("classes \"T\"\nclass A\nclass B\nA {link} B");
    for (arrow, help) in [
        ("<|--", "[extends: Shape]"),
        ("--|>", "[extends: Shape]"),
        ("<|..", "[implements: Shape]"),
        ("..|>", "[implements: Shape]"),
        ("*--", "[composition]"),
        ("--*", "[composition]"),
        ("o--", "[aggregation]"),
        ("--o", "[aggregation]"),
    ] {
        assert_error(&classes(arrow), 4, &format!("`{arrow}` is not a link"), help);
    }
    for arrow in ["||--o{", "}o--||", "|o..o|", "}|..|{"] {
        let source = format!("entities \"T\"\nentity a\nentity b\na {arrow} b : places");
        assert_error(&source, 4, "is not a link", "`customer 1 -- * order`");
    }
    // What looks like them and is right.
    let options = Options::default();
    for link in ["-- *", "1 -- 1..*", "* -- 1"] {
        assert!(compile(&classes(link), Path::new("."), &options).is_ok(), "{link}");
    }
    let names = "classes \"T\"\nclass o\nclass order\no--order\n";
    assert!(!compile(names, Path::new("."), &options).is_err_and(|error| error.message.contains("--o")));
}

#[test]
fn a_character_of_another_tool_is_explained() {
    for (line, character, help) in [
        ("service a 'Web shop'", "'", "straight double quotes"),
        ("service a “Web shop”", "“", "straight double quotes"),
        ("service a;", ";", "the end of its line"),
        ("// a note", "/", "starts with `#`"),
        ("%% a note", "%", "starts with `#`"),
        ("service a [icon=lock]", "=", "`[icon: lock]`"),
        ("a => b", "=", "`->`"),
        ("a → b", "→", "`->`"),
        ("a ->|yes| b", "|", "`a -> b \"…\"`"),
    ] {
        let source = format!("architecture \"T\"\n{line}");
        assert_error(&source, 2, &format!("unexpected character `{character}`"), help);
    }
}

#[test]
fn structural_mistakes_are_refused() {
    let start = "architecture \"T\"\n";
    assert_error("service api", 1, "not a kind of diagram", "`flowchart`");
    assert_error("", 1, "starts with its kind", "`architecture \"Order processing\"`");
    assert_error("architecture", 1, "expected the title", "double quotes");
    assert_error(&format!("{start}service a\nservice a"), 3, "declared twice", "own name");
    assert_error(&format!("{start}group g {{\nservice a"), 2, "never closed", "}");
    assert_error(&format!("{start}service a\n}}"), 3, "nothing to close", "remove");
    assert_error(&format!("{start}service a [highlight]\nservice b [highlight]"), 3, "line 2 is already", "keep");
    assert_error(&format!("{start}service a {{\nservice b\n}}"), 2, "cannot hold anything", "braces");
    assert_error(&format!("{start}service a\na -> a"), 3, "to itself", "description");
    assert_error(&format!("{start}group g {{\nservice a\n}}\na -> g"), 5, "something it contains", "elements");
    assert_error("architecture \"T\" [legend-dashed: \"Later\"]\nservice a", 1, "never uses", "remove");
}

#[test]
fn the_parts_of_a_statement_keep_their_order() {
    let service = |rest: &str| format!("architecture \"T\"\nservice api {rest}");
    assert_error(&service("icon browser"), 2, "nothing is expected here", "between brackets");
    assert_error(&service("[highlight] \"API\""), 2, "the text comes before the options", "");
    assert_error(&service("\"API\" \"validates\""), 2, "a single text", "options");
    assert_error(&service("[highlight] [icon: browser]"), 2, "already written", "same brackets");
    assert_error(&service("icon: browser"), 2, "unexpected character `:`", "`[icon: browser]`");
    let labelled = "architecture \"T\"\nservice a\nservice b\na -> b: \"x\"";
    assert_error(labelled, 4, "unexpected character `:`", "between double quotes");
}

#[test]
fn options_are_checked() {
    let service = |options: &str| format!("architecture \"T\"\nservice api {options}\nservice b");
    assert_error(&service("[]"), 2, "nothing between these brackets", "remove");
    assert_error(&service("[highlight"), 2, "never closed", "`]`");
    assert_error(&service("[\n  highlight\n  icon: browser"), 2, "never closed", "`]`");
    assert_error(&service("[highlight icon: browser]"), 2, "expected a comma", "`[highlight, icon: browser]`");
    assert_error(&service("[icon: browser, icon: key]"), 2, "`icon` is given twice", "keep one");
    assert_error(&service("[icon]"), 2, "`icon` has no value", "`[icon: browser]`");
    assert_error(&service("[icon:]"), 2, "expected the value of `icon`", "");
    assert_error(&service("[icon: \"browser\"]"), 2, "is a word", "without quotes");
    assert_error(&service("[description: fast]"), 2, "is a text", "double quotes");
    assert_error(&service("[highlight: yes]"), 2, "`highlight` has no value", "`[highlight]`");
    assert_error(&service("[\"validates\"]"), 2, "this text has no name", "description");
}

#[test]
fn only_what_has_an_order_is_numbered() {
    let refused = [
        "entities \"T\" [numbered]\nentity a",
        "states \"T\" [numbered]\nstate a",
        "timeline \"T\" [numbered]\nevent 2026-01 \"A\"",
        "git-graph \"T\" [numbered]\nbranch main",
    ];
    for source in refused {
        assert_error(source, 1, "`numbered` is not an option of", "`subtitle`");
    }
    for kind in ["architecture", "aws", "sequence"] {
        let source = format!("{kind} \"T\" [numbered]\nperson a\nperson b");
        assert_error(&source, 1, "no link to number", "remove");
        let svg =
            compile(&format!("{source}\na -> b\nb -> a \"back\""), Path::new("."), &Options::default()).unwrap().svg;
        assert!(svg.contains(">1</text>") && svg.contains(">2</text>") && !svg.contains(">3</text>"));
    }
    assert_error("flowchart \"T\" [numbered]\nevent a", 1, "no step to number", "remove");
}

#[test]
fn options_hold_on_one_line_or_on_several() {
    let svg = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let start = "architecture \"T\"\nservice order-api";
    let one = svg(&format!("{start} [highlight, icon: browser, description: \"a [b], c: {{d}}\"]"));
    let lines = "[\n  description: \"a [b], c: {d}\"  # a comment\n\n  icon: browser,\n  highlight\n]";
    assert_eq!(one, svg(&format!("{start} {lines}")));
    assert_eq!(one, svg(&format!("{start}[highlight,icon:browser,description:\"a [b], c: {{d}}\",]")));
    assert_eq!(one, svg(&format!("{start} \"Order API\" {lines}")), "a title has a default");
}

#[test]
fn names_follow_one_convention() {
    assert_error("architecture \"T\"\nservice Order_API", 2, "not a valid name", "`order-api \"Order_API\"`");
}

#[test]
fn the_words_of_the_language_are_names_like_any_other() {
    let compiles = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap();
    compiles(
        "architecture \"T\"\nservice service\ngroup grid {\nstore group\n}\nservice, grid -> highlight\nqueue highlight",
    );
    compiles("entities \"T\"\nentity branch\nentity copy\nbranch 1 -- * copy \"holds\"");
    compiles("sequence \"T\"\nservice alt\nservice else\nopt \"x\" {\nalt -> else\n}\nelse ..> alt");
}

#[test]
fn blocks_can_stand_on_one_line() {
    let svg = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let lines = "architecture \"T\"\ngroup g {\nservice a\n}\nservice b\na -> b";
    assert_eq!(svg(lines), svg(&lines.replace("{\nservice a\n}", "{ service a }")));
    let lines = "architecture \"T\"\ngroup g {\nservice a \"A\"\nservice service [icon: key]\nservice c\n}";
    let one = "architecture \"T\"\ngroup g { service a \"A\" service service [icon: key]  service c }";
    assert_eq!(svg(lines), svg(one));
    let lines = "tree \"T\"\nnode a {\nnode b {\nnode c\nnode node\n}\nnode d {\nnode e\n}\nnode f\n}";
    let one = "tree \"T\"\nnode a { node b { node c  node node } node d { node e }  node f }";
    assert_eq!(svg(lines), svg(one));
    let lines = "architecture \"T\"\ngroup g {\ngroup h {\nservice a\n}\nservice b\na -> b\n}";
    assert_eq!(svg(lines), svg("architecture \"T\"\ngroup g { group h { service a } service b\na -> b }"));
    let lines = "sequence \"T\"\nservice a\nservice b\nopt \"x\" {\nalt \"y\" {\na -> b\n} else \"z\" {\nb -> a\n}\n}";
    let one = "sequence \"T\"\nservice a\nservice b\nopt \"x\" { alt \"y\" { a -> b } else \"z\" { b -> a } }";
    assert_eq!(svg(lines), svg(one));
    // Outside a block, a line is one statement.
    assert_error("architecture \"T\"\nservice a  service b", 2, "nothing is expected here", "");
}

#[test]
fn arrows_of_other_languages_are_explained() {
    let source = "architecture \"T\"\nservice a\nservice b\na --> b";
    assert_error(source, 4, "`-->` is not a link", "`..>`");
}

#[test]
fn each_kind_has_its_vocabulary() {
    assert_error("architecture \"T\"\ndecision ok", 2, "not a statement of `architecture`", "`flowchart`");
    assert_error("architecture \"T\"\nvpc main {\nservice a\n}", 2, "not a statement of `architecture`", "`aws`");
    assert_error("aws \"T\"\nstore orders", 2, "not a statement of `aws`", "aws/dynamodb");
    assert_error("aws \"T\"\nservice orders", 2, "has no icon", "aws/lambda");
    assert_error("aws \"T\"\nservice orders [highlight, icon: aws/lambda]", 2, "not an option", "`icon`");
}

#[test]
fn data_models_are_checked() {
    let start = "entities \"T\"\nentity a\nentity b\n";
    assert_error(&format!("{start}a -> b"), 4, "joined by relations", "1 -- *");
    assert_error(&format!("{start}a 1 -- many b"), 4, "expected `1`", "1 -- *");
    assert_error(&format!("{start}group g {{\nentity c\n}}\na 1 -- * g"), 7, "is a group", "entities");
    assert_error("entities \"T\" [links: curved]\nentity a", 1, "`links` is not an option", "`subtitle`");
    assert_error("architecture \"T\"\nservice a\nservice b\na 1 -- * b", 4, "expected a link", "`a, b -> c`");
    let field = |line: &str| format!("{start}entity c {{\nid uuid [key]\n{line}\n}}");
    assert_error(&field("id text"), 6, "already has a field", "");
    assert_error(&field("name text unique"), 6, "says nothing about a field", "`[unique]`");
    assert_error(&field("name text [uniqe]"), 6, "not an option of a field", "`unique`");
    assert_error(&field("a_id uuid [key, null, ref: a]"), 6, "never null", "remove");
    assert_error(&field("a_id uuid -> a"), 6, "with an option", "`[ref: customer]`");
    assert_error(&field("a_id uuid [label: \"x\"]"), 6, "belongs to no relation", "ref");
    assert_error(&field("a_id uuid [ref: aa]"), 6, "not declared", "`a`");
    assert_error(&format!("{start}entity c {{\nid uuid"), 4, "never closed", "}");
    assert_error(
        &format!("{start}entity c [description: \"x\"] {{\nid uuid\n}}"),
        4,
        "description and fields",
        "keep one",
    );
}

#[test]
fn a_reference_is_a_relation() {
    let svg = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let start = "entities \"T\"\nentity a\nentity b\n";
    assert_eq!(svg(&format!("{start}a 1 -- * b")), svg(&format!("{start}a 1 -- 0..* b")));
    assert_ne!(svg(&format!("{start}a 1 -- * b")), svg(&format!("{start}a 1 -- 1..* b")));
    let model = |field: &str| format!("entities \"T\"\nentity a\nentity b {{\n{field}\n}}");
    assert!(svg(&model("a_id uuid [ref: a]")).contains(">FK<"));
    assert!(svg(&model("a_id uuid [unique, ref: a]")).contains(">FK UK<"));
    assert!(svg(&model("a_id uuid [null, ref: a]")).contains(">NULL<"));
}

#[test]
fn an_unexplained_dashed_link_is_a_warning() {
    let warnings = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap().warnings;
    let source = "architecture \"T\"\nservice a\nservice b\na ..> b";
    assert_eq!(warnings(source).len(), 1);
    assert!(warnings(source)[0].render("t.trame", source).starts_with("warning: "));
    let explained = source.replace("\"T\"", "\"T\" [legend-dashed: \"Later\"]");
    assert!(warnings(&explained).is_empty());
}

#[test]
fn grid_mistakes_are_refused() {
    let nodes = "architecture \"T\"\nservice a\nservice b\n";
    assert_error(&format!("{nodes}grid {{\na\n}}"), 3, "no cell", "row");
    assert_error(&format!("{nodes}grid {{\na b\na\n}}"), 6, "1 cells", "`.`");
    assert_error(&format!("{nodes}grid {{\na b\n. a\n}}"), 5, "rectangle", "adjacent");
    assert_error(&format!("{nodes}grid {{\na b\n}}\ngrid {{\nb a\n}}"), 7, "already has a grid", "keep one");
}

#[test]
fn a_diagnostic_underlines_the_mistake() {
    let source = "architecture \"T\"\nservice api\napi -> dbb";
    let rendered = error(source).render("t.trame", source);
    assert!(rendered.contains("--> t.trame:3:8"), "{rendered}");
    assert!(rendered.contains("3 | api -> dbb\n  |        ^^^"), "{rendered}");
}

#[test]
fn the_grid_of_the_source_is_respected() {
    let source = "architecture \"T\"\nservice a\nservice b\nservice c\na -> b, c\ngrid {\n  a  b\n  a  c\n}";
    assert_eq!(grid(source, &Options::default()).unwrap(), "grid {\n  a  b\n  a  c\n}\n");
}

fn with_lock(source: &str, lock: &str) -> Compiled {
    let options = Options { lock: Some(lock.to_owned()), ..Options::default() };
    compile(source, Path::new("examples"), &options).unwrap()
}

#[test]
fn a_lock_survives_a_new_wording_and_not_a_new_structure() {
    let source = "architecture \"T\"\nservice a\nservice b\nservice c\na -> b, c";
    let found = compile(source, Path::new("."), &Options::default()).unwrap().lock.unwrap();
    let (header, _) = found.split_once("grid").unwrap();
    let lock = format!("{header}grid {{\n  c  a  b\n}}\n");
    let composition = |source: &str, lock: &str| {
        grid(source, &Options { lock: Some(lock.to_owned()), ..Options::default() }).unwrap()
    };
    let kept = "grid {\n  c  a  b\n}\n";
    assert_eq!(composition(source, &lock), kept);
    assert_eq!(composition(&source.replace("service b", "service b \"Billing\" [icon: browser]"), &lock), kept);
    assert_eq!(
        composition(
            &source.replace("\"T\"", "\"T\" [links: curved]").replace("service a", "service a [highlight]"),
            &lock
        ),
        kept
    );

    let recomposed = |source: &str, lock: &str| with_lock(source, lock).lock.is_some();
    assert!(!recomposed(source, &lock));
    assert!(recomposed(&format!("{source}\nb -> c"), &lock));
    assert!(recomposed(source, &lock.replace("c  a  b", "c  a")), "a damaged lock is replaced");
    assert!(recomposed(source, "<<<<<<< HEAD"));
    assert!(!recomposed(&format!("{source}\ngrid {{\na b c\n}}"), &lock), "the grid of the author wins");
}

/// Every kind has a page that the README leads to, with a drawing and a source that compiles.
#[test]
fn every_kind_has_its_example() {
    let readme = std::fs::read_to_string("README.md").unwrap();
    let gallery = std::fs::read_to_string("docs/kinds/README.md").unwrap();
    for kind in kinds() {
        let drawn = format!("<a href=\"{kind}.md\"><img src=\"../../examples/");
        assert!(gallery.contains(&drawn), "docs/kinds/README.md has no drawing for `{kind}`");
        let path = format!("docs/kinds/{kind}.md");
        assert!(readme.contains(&format!("]({path})")), "the README does not lead to `{path}`");
        let page = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("`{kind}` has no page `{path}`"));
        let start = format!("{kind} \"");
        assert!(blocks(&page).any(|block| block.starts_with(&start)), "{path} has no source for `{kind}`");
        let is_drawn = |path: std::path::PathBuf| {
            let is_source = path.extension().is_some_and(|extension| extension == "trame");
            is_source
                && std::fs::read_to_string(&path).unwrap().starts_with(&start)
                && page.contains(&format!("(../../examples/{}.svg)", path.file_stem().unwrap().display()))
        };
        let mut examples = std::fs::read_dir("examples").unwrap();
        assert!(examples.any(|entry| is_drawn(entry.unwrap().path())), "{path} has no drawing for `{kind}`");
    }
}

#[test]
fn the_sources_of_the_documentation_compile() {
    let kinds = kinds();
    for (path, page) in documentation() {
        for source in blocks(&page).filter(|block| kinds.iter().any(|kind| block.starts_with(&format!("{kind} \"")))) {
            let compiled = compile(source, Path::new("."), &Options::default());
            assert!(compiled.is_ok(), "{}", compiled.unwrap_err().render(&path.display().to_string(), source));
        }
    }
}

/// The README shows the sources of two of its drawings, and every drawing in the theme of the reader.
#[test]
fn the_readme_shows_the_examples_as_they_are() {
    let readme = std::fs::read_to_string("README.md").unwrap();
    for name in ["order-processing", "photo-sharing"] {
        let source = std::fs::read_to_string(format!("examples/{name}.trame")).unwrap();
        assert!(
            blocks(&readme).any(|block| block.trim_end() == source.trim_end()),
            "the source of `{name}` has changed"
        );
    }
    let drawings: Vec<_> =
        readme.split("src=\"examples/").skip(1).map(|rest| rest.split('.').next().unwrap()).collect();
    assert!(!drawings.is_empty());
    for name in drawings {
        let source = std::fs::read_to_string(format!("examples/{name}.trame")).unwrap();
        let lock = std::fs::read_to_string(format!("examples/{name}.trame.lock")).ok();
        let options = Options { theme: Some("dark".to_owned()), lock };
        let path = format!("docs/images/dark/{name}.svg");
        let expected = std::fs::read_to_string(&path).unwrap();
        assert!(compile(&source, Path::new("examples"), &options).unwrap().svg == expected, "{path} has changed");
        assert!(readme.contains(&format!("srcset=\"{path}\"")), "the README has no dark drawing for `{name}`");
    }
}

#[test]
fn the_links_of_the_documentation_lead_somewhere() {
    for (path, page) in documentation() {
        let markdown = page.split("](").skip(1).filter_map(|rest| rest.split(')').next());
        let html = ["src=\"", "srcset=\"", "href=\""]
            .into_iter()
            .flat_map(|attribute| page.split(attribute).skip(1).filter_map(|rest| rest.split('"').next()));
        for link in markdown.chain(html).filter(|link| !link.starts_with("http")) {
            let target = link.split('#').next().unwrap();
            assert!(path.parent().unwrap().join(target).exists(), "{}: `{link}` leads nowhere", path.display());
        }
    }
}

fn kinds() -> Vec<String> {
    let help = error("nothing \"T\"").help.unwrap();
    help.split('`').skip(1).step_by(2).map(str::to_owned).collect()
}

/// The fenced blocks of a page.
fn blocks(page: &str) -> impl Iterator<Item = &str> {
    page.split("```").skip(1).step_by(2).map(str::trim_start)
}

/// The README, the pages of `docs/` and those next to them, with their paths.
fn documentation() -> Vec<(std::path::PathBuf, String)> {
    let mut paths: Vec<_> = ["README.md", "CONTRIBUTING.md", "editors/vscode/README.md"].map(Into::into).to_vec();
    for folder in ["docs", "docs/kinds"] {
        let pages = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        paths.extend(pages.filter(|path| path.extension().is_some_and(|extension| extension == "md")));
    }
    paths.into_iter().map(|path| (path.clone(), std::fs::read_to_string(path).unwrap())).collect()
}

#[test]
fn a_text_that_the_font_cannot_draw_is_refused_where_it_is() {
    let refused = [
        ("architecture \"T\" [subtitle: \"漢\"]\nservice a", 1),
        ("architecture \"T\" [legend-dashed: \"漢\"]\nservice a\nservice b\na ..> b", 1),
        ("architecture \"T\"\nservice a [description: \"漢\"]", 2),
        ("architecture \"T\"\nservice 漢", 2),
        ("sequence \"T\"\nservice a\nsection \"漢\" {\na -> a\n}", 3),
        ("sequence \"T\"\nservice a\nopt \"漢\" {\na -> a\n}", 3),
        ("states \"T\"\nstate a\na -> a \"漢\"", 3),
        ("entities \"T\"\nentity a {\nid uuid [ref: a, label: \"漢\"]\n}", 3),
    ];
    for (source, line) in refused {
        assert_error(source, line, "has no `漢`", "Latin letters");
    }
    let compared = trame::diff("architecture \"T\"\nservice a", "architecture \"T\"\nservice a \"漢\"");
    assert_eq!(compared.expect_err("the font has no such letter").1.span.map(|span| span.line), Some(2));
}

#[test]
fn what_is_in_the_wrong_place_is_explained() {
    assert_error("architecture \"T\" {\nservice a\n}", 1, "has no braces", "on the lines that follow");
    assert_error(
        "architecture \"T\"\nsubtitle \"S\"",
        2,
        "`subtitle` is not",
        "first line: `architecture \"…\" [subtitle: …]`",
    );
    assert_error("architecture \"T\" [links: wavy]\nservice a", 1, "`links` cannot be `wavy`", "`curved`");
    assert_error("architecture \"T\"\nservice a\ngrid", 3, "expected `{` and the rows of the grid", "");
    let inside = "architecture \"T\"\ngroup g {\nservice a\nservice b\n}\nservice c\ngrid {\na c b\n}";
    assert_error(inside, 2, "`c` sits inside the frame of `g`", "a block of cells of their own");
    let relation = "entities \"T\"\nentity employee\nemployee 1 -- * employee \"manages\"";
    assert_error(relation, 3, "a relation of an entity with itself has no label", "[ref: employee]");
    assert_error("git-graph \"T\"\nbranch 1.2", 2, "not a valid name", "");
    assert_error("timeline \"T\"\nevent 0000 \"a\"", 2, "`0000` does not exist", "0001 to 9999");
}

#[test]
fn a_text_can_hold_quotes_and_backslashes() {
    let svg = compile(
        r#"architecture "T"
service a "C:\\ and \"x\"""#,
        Path::new("."),
        &Options::default(),
    )
    .unwrap()
    .svg;
    assert!(svg.contains(r"C:\ and &quot;x&quot;") || svg.contains(r#"C:\ and "x""#), "{svg}");
    assert_error(
        r#"architecture "T"
service a "C:\temp""#,
        2,
        "escapes nothing",
        r"`\\`",
    );
}

#[test]
fn a_theme_needs_a_file_and_a_colour_for_its_groups() {
    let error = |theme: &str| {
        let options = Options { theme: Some(theme.to_owned()), ..Options::default() };
        compile("architecture \"T\"\nservice a", Path::new(env!("CARGO_TARGET_TMPDIR")), &options).unwrap_err()
    };
    let missing = error("missing.toml");
    assert!(missing.message.contains("cannot read the theme `missing.toml`"), "{missing:?}");
    let light = std::fs::read_to_string("themes/light.toml").unwrap();
    let start = light.find("groups = [").unwrap();
    let end = start + light[start..].find(']').unwrap() + 1;
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-groups.toml");
    std::fs::write(path, light.replace(&light[start..end], "groups = []")).unwrap();
    let empty = error("no-groups.toml");
    assert!(empty.message.contains("has no group colour"), "{empty:?}");
}

#[test]
fn a_chain_is_a_way_to_write_several_links() {
    let drawn = |source: &str| compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let same = [
        ("architecture \"T\"\nservice a\nservice b\nservice c\nservice d\n", "a, b -> c ..> d", "a, b -> c\nc ..> d"),
        ("flowchart \"T\"\nstep a\nstep b\nstep c\nstep d\n", "a -> b, c -> d", "a -> b, c\nb, c -> d"),
        ("states \"T\"\nstate a\n", "start -> a -> end", "start -> a\na -> end"),
        ("sequence \"T\"\nservice a\nservice b\n", "a -> b -> b ..> a", "a -> b\nb -> b\nb ..> a"),
        ("classes \"T\"\nclass A\nclass B\nclass C\n", "A 1 -- 2..5 B * -- C", "A 1 -- 2..5 B\nB * -- C"),
        ("entities \"T\"\nentity a\nentity b\nentity c\n", "a 1 -- * b * -- 1 c", "a 1 -- * b\nb * -- 1 c"),
        (
            "architecture \"T\" [delta]\nservice a\nservice b\nservice c\n",
            "a -> b -> c [added]",
            "a -> b [added]\nb -> c [added]",
        ),
    ];
    for (start, chain, links) in same {
        assert!(drawn(&format!("{start}{chain}")) == drawn(&format!("{start}{links}")), "{chain}");
    }
    let start = "architecture \"T\"\nservice a\nservice b\nservice c\n";
    assert_error(&format!("{start}a -> b -> c \"calls\""), 5, "has no label", "on its own line");
    assert_error(&format!("{start}a -> b -> d"), 5, "`d` is not declared", "did you mean");
    for wrong in ["a -> -> b", "a -> b ->", "-> a -> b"] {
        let error = error(&format!("{start}{wrong}"));
        assert_eq!(error.span.map(|span| span.line), Some(5), "{wrong}: {error:?}");
    }
    assert_error("sankey \"T\"\nnode a\nnode b\nnode c\na -> b -> c 5", 5, "expected the quantity", "");
}

#[test]
fn the_habits_of_databases_are_explained() {
    let field = |field: &str| format!("entities \"T\"\nentity a {{\n  {field}\n}}");
    assert_error(&field("id int primary key"), 3, "`primary` says nothing about a field", "`[key]`");
    assert_error(&field("id int REFERENCES b"), 3, "`REFERENCES` says nothing", "`[ref: customer]`");
    assert_error(&field("id int not null"), 3, "`not` says nothing", "`[null]`");
    assert_error(&field("id int [pk]"), 3, "`pk` is not an option of a field", "did you mean `key`?");
    assert_error(&field("id int [fk: b]"), 3, "`fk` is not an option of a field", "did you mean `ref`?");
    assert_error(&field("id int [nullable]"), 3, "`nullable` is not an option", "did you mean `null`?");
    // Only where the option exists: here, the list of what a step takes.
    assert_error("flowchart \"T\"\nstep a [pk]", 2, "`pk` is not an option of `step`", "its options are");
    assert_error("tree \"T\"\nroot a", 2, "`root` is not a statement of `tree`", "write `node`");
}
