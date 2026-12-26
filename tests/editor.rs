//! What the editor is told, on sources that are being written: `|` is the cursor.

use d6s::editor::{Category, Position, Symbol, complete, describe, occurrences, symbols};

fn cursor(marked: &str) -> (String, Position) {
    let (before, after) = marked.split_once('|').expect("a cursor");
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
    (format!("{before}{after}"), Position { line, column })
}

fn labels(marked: &str) -> Vec<String> {
    let (source, at) = cursor(marked);
    complete(&source, at).1.into_iter().map(|completion| completion.label).collect()
}

#[track_caller]
fn assert_proposes(marked: &str, wanted: &[&str], refused: &[&str]) {
    let labels = labels(marked);
    let has = |label: &&&str| labels.iter().any(|known| known == **label);
    assert!(wanted.iter().all(|label| has(&label)), "{marked}\n{labels:?}");
    assert!(!refused.iter().any(|label| has(&label)), "{marked}\n{labels:?}");
}

const SHOP: &str = "architecture \"Shop\"\nservice api \"API\"\ngroup data {\n  store orders\n}\n";

#[test]
fn the_first_word_is_a_kind() {
    assert_proposes("|", &["architecture", "timeline", "git-graph"], &["service"]);
    assert_proposes("arch|", &["architecture"], &[]);
    assert_eq!(labels("architecture |"), Vec::<String>::new());
}

#[test]
fn a_line_starts_with_a_statement_or_a_name() {
    assert_proposes(&format!("{SHOP}|"), &["service", "group", "grid", "api", "data", "orders"], &["lane", "entity"]);
    assert_proposes("swimlane \"T\"\n|", &["lane"], &["group"]);
    assert_proposes("timeline \"T\"\n  |", &["event", "period", "section"], &["group"]);
    assert_proposes("layers \"T\"\n|", &["layer", "across", "component"], &["group", "grid"]);
    assert_proposes("sankey \"T\"\n|", &["node", "stage"], &["group", "grid"]);
    assert_proposes("tree \"T\"\nnode a {\n  |", &["node"], &["group", "grid", "service"]);
    assert_proposes("mindmap \"T\"\nidea a {\n  |", &["idea"], &["group", "grid", "node"]);
}

#[test]
fn a_link_goes_to_a_name() {
    assert_proposes(&format!("{SHOP}api -> |"), &["orders", "data", "api"], &["service"]);
    assert_proposes(&format!("{SHOP}api -> orders, |"), &["data"], &["service"]);
    assert_proposes(&format!("{SHOP}api -> orders -> |"), &["data"], &["service"]);
    assert_proposes(&format!("api ..> or|\n{SHOP}"), &[], &["orders"]);
    assert_proposes("states \"T\"\nstate draft\ndraft -> |", &["draft", "end"], &[]);
    assert_proposes("git-graph \"T\"\nbranch main\ncommit |", &["main"], &["commit"]);
    assert_proposes("swimlane \"T\"\nlane a {\n  step one\n}\nphase \"P\" { |", &["one", "a"], &["step"]);
    assert_proposes("sankey \"T\"\nnode a\nnode b\na -> |", &["a", "b"], &["node"]);
    // Nothing to say about the text and what follows it.
    assert_eq!(labels(&format!("{SHOP}api -> orders |")), Vec::<String>::new());
}

#[test]
fn brackets_hold_the_options_that_are_left() {
    assert_proposes(&format!("{SHOP}queue events [|"), &["description", "icon", "highlight"], &["added", "subtitle"]);
    assert_proposes(&format!("{SHOP}queue events [highlight, |]"), &["description", "icon"], &["highlight"]);
    assert_proposes("architecture \"T\" [\n  subtitle: \"x\"\n  |\n]\n", &["delta", "theme"], &["subtitle", "added"]);
    assert_proposes("architecture \"T\" [delta]\nservice api [|", &["added", "removed", "changed", "icon"], &[]);
    assert_proposes("sankey \"T\" [|", &["unit", "subtitle", "theme"], &["links", "delta", "numbered"]);
    assert_proposes("sankey \"T\"\nnode a [|", &["highlight"], &["icon", "description"]);
    assert_proposes("entities \"T\"\nentity order {\n  id uuid [|", &["key", "null", "ref"], &["highlight"]);
}

#[test]
fn an_option_proposes_its_values() {
    assert_proposes(&format!("{SHOP}queue events [icon: |]"), &["browser", "none", "aws/lambda"], &["highlight"]);
    assert_proposes("architecture \"T\" [theme: |", &["light", "dark"], &[]);
    assert_proposes("architecture \"T\" [links: |", &["curved", "orthogonal"], &[]);
    assert_proposes("tree \"T\" [direction: |", &["down", "right"], &["curved"]);
    assert_proposes("entities \"T\"\nentity a\nentity b {\n  a_id uuid [ref: |]\n}", &["a", "b"], &[]);
}

#[test]
fn a_class_proposes_the_ones_it_can_name() {
    let source = "classes \"T\"\ninterface Port\nclass Shape\nenumeration Color {\n  red\n}\n";
    assert_proposes(&format!("{source}class Circle [|"), &["extends", "implements", "abstract"], &["composition"]);
    assert_proposes(&format!("{source}class Circle [extends: |]"), &["Shape"], &["highlight"]);
    assert_proposes(&format!("{source}class Circle [implements: |]"), &["Port"], &["highlight"]);
    assert_proposes(&format!("{source}Shape -- Port [|"), &["composition", "aggregation"], &["extends"]);
    assert_proposes(&format!("{source}class Circle {{\n  # origin(): Point [|"), &["abstract"], &["extends"]);
}

#[test]
fn texts_and_comments_are_free() {
    assert_eq!(labels(&format!("{SHOP}service x \"an |")), Vec::<String>::new());
    assert_eq!(labels(&format!("{SHOP}# the |")), Vec::<String>::new());
}

#[test]
fn the_letters_already_there_are_replaced() {
    let (source, at) = cursor(&format!("{SHOP}  queue events [ico|"));
    let (start, completions) = complete(&source, at);
    assert_eq!(start, 17);
    let icon = completions.iter().find(|completion| completion.label == "icon").unwrap();
    assert_eq!((icon.category, icon.snippet.as_str()), (Category::Option, "icon: "));
}

fn places(marked: &str) -> Vec<(usize, usize, bool)> {
    let (source, at) = cursor(marked);
    let found = occurrences(&source, at).into_iter();
    found.map(|occurrence| (occurrence.span.line, occurrence.span.column, occurrence.is_declaration)).collect()
}

#[test]
fn a_name_is_found_everywhere() {
    let source =
        "architecture \"api\"\nservice ap|i \"api\"\nstore orders\napi -> orders \"api\"\ngrid {\n  api orders\n}";
    let everywhere = [(2, 9, true), (4, 1, false), (6, 3, false)];
    assert_eq!(places(source), everywhere);
    assert_eq!(places(&source.replace('|', "").replace("api -> ", "|api -> ")), everywhere);
    assert_eq!(
        places("entities \"T\"\nentity a|\nentity b {\n  a a [ref: a]\n}\na 1 -- * b"),
        [(2, 8, true), (4, 13, false), (6, 1, false)]
    );
    assert_eq!(places("git-graph \"T\"\nbranch main\ncommit m|ain"), [(2, 8, true), (3, 8, false)]);
    let phases = "swimlane \"T\"\nlane a {\n  step one\n}\nphase \"P\" { o|ne }";
    assert_eq!(places(phases), [(3, 8, true), (5, 13, false)]);
    // A quantity is not a name.
    let flows = "sankey \"T\"\nnode a|\nnode b\na -> b 12";
    assert_eq!(places(flows), [(2, 6, true), (4, 1, false)]);
    assert_eq!(places("sankey \"T\"\nnode a\nnode b\na -> b 1|2\n"), []);
    assert_eq!(places("tree \"T\"\nnode a {\n  node b|\n}"), [(3, 8, true)]);
    assert_eq!(places("mindmap \"T\"\nidea a { idea b|  idea c }"), [(2, 15, true)]);
    let classes = "classes \"T\"\ninterface A\ninterface B|\nclass C [implements: A, B]\nC 1 -- 0..* B \"B\"";
    assert_eq!(places(classes), [(3, 11, true), (4, 25, false), (5, 13, false)]);
    assert_eq!(places("architecture \"T\"\nservice api \"a |b\""), []);
}

/// What is said about the word that follows the cursor: how it is written, and what it does.
#[track_caller]
fn assert_describes(marked: &str, code: &str, help: &str) {
    let (source, at) = cursor(marked);
    let description = describe(&source, at).expect("a description");
    assert_eq!(description.code, code, "{marked}");
    assert!(description.help.contains(help) && (help.is_empty() == description.help.is_empty()), "{description:?}");
}

#[test]
fn what_is_under_the_cursor_is_described() {
    let schedule = "gantt \"Move\" [start: 2027-03-01]\ntask lease \"Lease\" [duration: 2w, start: 2027-04-12]\n";
    assert_describes(&format!("|{schedule}"), "gantt \"Title\"", "schedule of a project");
    assert_describes(&schedule.replace("task", "ta|sk"), "task design \"Design\" [duration: 2w]", "takes time");
    assert_describes(&schedule.replace("duration", "dura|tion"), "duration: 2w", "How long");
    assert_describes(&schedule.replace("2w", "|2w"), "duration: 2w", "How long");
    // The same option says something else on the first line and on a task.
    assert_describes(&schedule.replacen("start", "|start", 1), "start: 2027-03-01", "first day of the schedule");
    assert_describes(&schedule.replace(", start", ", |start"), "start: 2027-03-15", "not before");
    // A name shows its declaration, from a link or from an option.
    assert_describes(&format!("{SHOP}api -> or|ders"), "store orders", "");
    assert_describes(&format!("{SHOP}a|pi -> orders"), "service api \"API\"", "");
    let model = "entities \"T\"\nentity customer {\n  id uuid [key]\n}\nentity order {\n  c uuid [ref: |customer]\n}\n";
    assert_describes(model, "entity customer", "");
    assert_describes(&model.replace("ref: |", "|ref: "), "ref: customer", "foreign key");
    assert_describes("quadrant \"T\"\naxis effort\naxis value\nitem a [|effort: 30, value: 80]", "effort: 50", "axis");
    let delta = "architecture \"T\" [delta]\nservice api [|added]\n";
    assert_describes(delta, "added", "new version");
    assert_eq!(describe(&delta.replace(['|'], "").replace(" [delta]", ""), Position { line: 2, column: 14 }), None);
}

#[test]
fn texts_and_comments_are_not_described() {
    for marked in ["architecture \"Sh|op\"\n", "architecture \"Shop\" # ser|vice\n", "architecture \"Shop\"\n|\n", "|"]
    {
        let (source, at) = cursor(marked);
        assert_eq!(describe(&source, at), None, "{marked}");
    }
}

fn titles(symbols: &[Symbol]) -> String {
    let title = |symbol: &Symbol| match symbol.children.as_slice() {
        [] => symbol.title.clone(),
        children => format!("{} ({})", symbol.title, titles(children)),
    };
    symbols.iter().map(title).collect::<Vec<_>>().join(", ")
}

#[test]
fn the_outline_follows_the_blocks() {
    assert_eq!(titles(&symbols(SHOP)), "API, data (orders)");
    let timeline =
        "timeline \"T\"\nsection \"One\" {\n  event 2026 \"a\"\n  period 2026..2027 \"b\"\n}\nsection \"Two\" {";
    assert_eq!(titles(&symbols(timeline)), "One (a, b), Two");
    let layers = "layers \"T\"\nlayer one { component a \"A\"  component b \"B\" }\nlayer two\nacross side";
    assert_eq!(titles(&symbols(layers)), "one (A, B), two, side");
    assert_eq!(
        titles(&symbols("sankey \"T\"\nstage one \"First\" {\n  node a \"A\"\n}\nstage two {")),
        "First (A), two"
    );
    let tree = "tree \"T\"\nnode a {\n  node b \"B\" {\n    node c\n  }\n  node d\n}";
    assert_eq!(titles(&symbols(tree)), "a (B (c), d)");
    let map = "mindmap \"T\"\nidea a { idea b { idea c \"C\" }  idea d }\nidea e";
    assert_eq!(titles(&symbols(map)), "a (b (C), d), e");
    // A description is not a title.
    assert_eq!(titles(&symbols("architecture \"T\"\nstore orders [description: \"PostgreSQL\"]")), "orders");
    let group = &symbols(SHOP)[1];
    assert_eq!((group.span.line, group.last_line), (3, 5));
}

/// An editor asks at any moment: no prefix of an example can make it fail.
#[test]
fn every_prefix_of_every_example_has_an_answer() {
    for entry in std::fs::read_dir("examples").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "d6s") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        for (end, _) in source.char_indices().step_by(7) {
            let start = &source[..end];
            let at = Position {
                line: start.matches('\n').count() + 1,
                column: start.rsplit('\n').next().unwrap().chars().count() + 1,
            };
            for source in [start, &source] {
                complete(source, at);
                describe(source, at);
                occurrences(source, at);
                symbols(source);
            }
        }
        // Every name leads to its declaration.
        for (index, line) in source.lines().enumerate() {
            let at = Position { line: index + 1, column: 1 };
            let found = occurrences(&source, at);
            let is_link = found.iter().any(|occurrence| occurrence.span.line == index + 1);
            let is_known = found.iter().any(|occurrence| occurrence.is_declaration);
            assert!(!is_link || is_known || line.starts_with("start"), "{}: {line}", path.display());
        }
    }
}
