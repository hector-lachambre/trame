//! Sankey diagrams: what is written is what is drawn, to scale, and every mistake is explained on its line.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;

use common::{Random, drawn, texts};
use trame::{Diagnostic, Options, compile, grid};

fn svg(source: &str) -> String {
    let compiled = compile(source, Path::new("."), &Options::default());
    let compiled = compiled.unwrap_or_else(|error| panic!("{}\n{source}", error.render("t.trame", source)));
    assert!(compiled.lock.is_none(), "the order is always the same, so there is nothing to keep");
    compiled.svg
}

fn error(source: &str) -> Diagnostic {
    compile(source, Path::new("."), &Options::default()).expect_err(source)
}

/// `lines` start on the second line of the source.
#[track_caller]
fn assert_error(lines: &str, line: usize, message: &str, help: &str) {
    let error = error(&format!("sankey \"T\"\n{lines}"));
    assert_eq!(error.span.map(|span| span.line), Some(line), "{error:?}");
    assert!(error.message.contains(message), "{error:?}");
    assert!(error.help.as_deref().unwrap_or_default().contains(help), "{error:?}");
}

/// Three nodes, on the lines 2 to 4.
const NODES: &str = "node a\nnode b\nnode c";

#[test]
fn a_flow_has_two_ends_and_a_quantity() {
    let flow = |line: &str| format!("{NODES}\n{line}");
    assert_error(&flow("a -> b"), 5, "expected the quantity", "`a -> b 46`");
    assert_error(&flow("a -> b many"), 5, "`many` is not a quantity", "`12.5`");
    assert_error(&flow("a -> b 46k"), 5, "`46k` is not a quantity", "plain number");
    assert_error(&flow("a -> b 1e3"), 5, "is not a quantity", "plain number");
    assert_error(&flow("a -> b .5"), 5, "is not a quantity", "`12.5`");
    assert_error(&flow("a -> b 12,5"), 5, "after a point", "`12.5`");
    assert_error(&flow("a -> b 12 500"), 5, "a single number", "without a space");
    assert_error(&flow("a -> b 12 k€"), 5, "unexpected character `€`", "");
    assert_error(&flow("a -> b 12 k"), 5, "a single number", "unit: \"k€\"");
    assert_error(&flow("a -> b -5"), 5, "no sign", "the other way");
    assert_error(&flow("a -> b 0"), 5, "nothing goes through", "remove it");
    assert_error(&flow("a -> b 0.0"), 5, "nothing goes through", "remove it");
    assert_error(&flow("a -> b 0.1234567"), 5, "too many digits", "unit");
    assert_error(&flow("a -> b 1234567890123"), 5, "too many digits", "unit");
    assert_error(&flow("a -> b 12 \"rent\""), 5, "has no text", "nodes");
    assert_error(&flow("a -> b 12 [highlight]"), 5, "`highlight` is not an option of a link", "takes no option");
    assert_error(&flow("a -> b, c 12"), 5, "a single target", "one line for each");
    assert_error(&flow("a, b -> c 12"), 5, "a single source", "one line for each");
    assert_error(&flow("a ..> b 12"), 5, "expected `->`", "one way");
    assert_error(&flow("a <-> b 12"), 5, "expected `->`", "one way");
    assert_error(&flow("a ->> b 12"), 5, "expected `->`", "one way");
    assert_error(&flow("a -> 12"), 5, "expected the node", "`product -> compute 46`");
    assert_error(&flow("a -> 1"), 5, "expected the node", "`product -> compute 46`");
}

#[test]
fn flows_join_declared_nodes_once() {
    let flows = |lines: &str| format!("{NODES}\n{lines}");
    assert_error(&flows("a -> storage 12"), 5, "`storage` is not declared", "`node storage`");
    assert_error(&flows("a -> b 12.5\na -> b 30"), 6, "line 5 already has this flow", "`a -> b 42.5`");
    assert_error(&flows("a -> b 12000\na -> b 500"), 6, "already has this flow", "`a -> b 12500`");
    assert_error(&flows("a -> b 12"), 4, "`c` has no flow", "remove it");
    assert_error("node a", 2, "`a` has no flow", "`a -> other 12`");
    assert_error("a -> b 12", 2, "`a` is not declared", "`node a`");
    assert!(error("sankey \"T\"").message.contains("no element"));
}

#[test]
fn nothing_comes_back() {
    let flows = |lines: &str| format!("{NODES}\n{lines}");
    assert_error(&flows("a -> a 1"), 5, "a cycle", "node of its own");
    assert_error(&flows("a -> b 1\nb -> a 1"), 6, "`a` already leads to `b`", "node of its own");
    assert_error(&flows("a -> b 1\nb -> c 1\nc -> a 1"), 7, "`a` already leads to `c`", "node of its own");
}

#[test]
fn stages_follow_each_other() {
    let stages = "stage one {\nnode a\nnode b\n}\nstage two {\nnode c\n}";
    assert_error(&format!("{stages}\na -> b 1"), 9, "from the stage `one` to the stage `one`", "a later stage");
    assert_error(&format!("{stages}\na -> c 1\nb -> c 2\nc -> a 1"), 11, "from the stage `two`", "a later stage");
    assert_error(&format!("{stages}\none -> c 1"), 9, "`one` is a stage", "each of its nodes");
    assert_error(&format!("{stages}\nnode d\na -> c 1\nb -> d 1"), 9, "outside the stages", "`stage one {`");
    assert_error("stage one {\nstage two {\nnode a\n}\n}", 3, "inside the stage `one`", "follow each other");
    assert_error("stage one {\n}\nnode a\nnode b\na -> b 1", 2, "the stage `one` is empty", "add an element");
    assert_error("stage one", 2, "expected `{`", "`stage finance");
}

#[test]
fn other_statements_are_explained() {
    assert_error("group g {\nnode a\n}", 2, "not a statement of `sankey`", "`stage`");
    assert_error("grid {\na\n}", 2, "not a statement of `sankey`", "orders the nodes");
    assert_error("service a", 2, "not a statement of `sankey`", "`node`");
    assert_error("node a [icon: browser]", 2, "`icon` is not an option of `node`", "`highlight`");
    assert!(error("sankey \"T\" [links: curved]").message.contains("`links` is not an option of `sankey`"));
    assert!(error("sankey \"T\" [unit: \"漢\"]\nnode a\nnode b\na -> b 1").message.contains("no `漢`"));
    let other = error("architecture \"T\"\nservice a\nservice b\na -> b 12");
    assert!(other.message.contains("a label is a text"), "{other:?}");
    assert!(
        grid("sankey \"T\"\nnode a\nnode b\na -> b 1", &Options::default()).unwrap_err().message.contains("no grid")
    );
}

fn warnings(lines: &str) -> Vec<Diagnostic> {
    let source = format!("sankey \"T\"\n{lines}");
    compile(&source, Path::new("."), &Options::default()).unwrap().warnings
}

#[test]
fn what_is_lost_or_created_is_a_warning() {
    let found = warnings(&format!("{NODES}\na -> b 58\nb -> c 55.5"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].span.unwrap().line, 3);
    assert_eq!(found[0].message, "`b` receives 58 and sends 55.5: 2.5 goes nowhere");
    let found = warnings(&format!("{NODES}\na -> b 1\nb -> c 3"));
    assert_eq!(found[0].message, "`b` receives 1 and sends 3: 2 comes from nowhere");
    // The floating point sum of the first two is 0.30000000000000004.
    assert!(warnings(&format!("{NODES}\nnode d\na -> c 0.1\nb -> c 0.2\nc -> d 0.3")).is_empty());
}

#[test]
fn a_flow_too_small_for_the_scale_is_a_warning() {
    let found = warnings(&format!("{NODES}\na -> b 1\na -> c 900"));
    assert!(found.is_empty(), "a higher drawing shows it: {found:?}");
    let found = warnings(&format!("{NODES}\na -> b 1\na -> c 5000"));
    assert_eq!((found.len(), found[0].span.unwrap().line), (1, 5));
    assert!(found[0].message.contains("too small for the scale"));
}

#[derive(Debug, Clone, Copy)]
struct Bar {
    left: f64,
    top: f64,
    height: f64,
}

/// The bars of the nodes, in the order they are drawn: stage after stage, each one from top to bottom.
fn bars(svg: &str) -> Vec<Bar> {
    let value = |line: &str, name: &str| -> f64 {
        line.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
    };
    let lines = svg.lines().filter(|line| line.starts_with("<rect x=") && value(line, "width") == 16.0);
    lines.map(|line| Bar { left: value(line, "x"), top: value(line, "y"), height: value(line, "height") }).collect()
}

/// A ribbon, read from its path, or a line when it is thin: both ends, how high it is at each of them, and its title.
#[derive(Debug)]
struct Flow {
    from: (f64, f64),
    to: (f64, f64),
    heights: (f64, f64),
    title: String,
}

fn flows(svg: &str) -> Vec<Flow> {
    let flow = |line: &str| {
        let title = line.split("<title>").nth(1)?.split('<').next()?.to_owned();
        let data = line.strip_prefix("<path d=\"M")?.split(['Z', '"']).next()?;
        let stroke = line.split("stroke-width=\"").nth(1).map(|rest| rest.split('"').next().unwrap().parse().unwrap());
        let (way, back) = data.split_once('V').unwrap_or((data, ""));
        let spaced = |data: &str| -> Vec<(char, Vec<f64>)> {
            let mut commands: Vec<(char, String)> = vec![('M', String::new())];
            for c in data.chars() {
                match c {
                    'H' | 'C' => commands.push((c, String::new())),
                    _ => commands.last_mut().unwrap().1.push(c),
                }
            }
            let numbers = |text: String| text.split_whitespace().map(|n| n.parse().unwrap()).collect();
            commands.into_iter().map(|(c, text)| (c, numbers(text))).collect()
        };
        let follow = |mut at: (f64, f64), commands: &[(char, Vec<f64>)]| {
            for (command, numbers) in commands {
                at = if *command == 'H' { (numbers[0], at.1) } else { (numbers[4], numbers[5]) };
            }
            at
        };
        let way = spaced(way);
        let from = (way[0].1[0], way[0].1[1]);
        let to = follow(from, &way[1..]);
        if let Some(height) = stroke {
            let top = |(x, y): (f64, f64)| (x, y - height / 2.0);
            return Some(Flow { from: top(from), to: top(to), heights: (height, height), title });
        }
        let back = spaced(back);
        let bottom = back[0].1[0];
        let end = follow((to.0, bottom), &back[1..]);
        assert!((end.0 - from.0).abs() < 0.02, "a ribbon is closed: {line}");
        Some(Flow { from, to, heights: (end.1 - from.1, bottom - to.1), title })
    };
    svg.lines().filter_map(flow).collect()
}

/// The number that ends the title of a ribbon.
fn quantity(flow: &Flow) -> f64 {
    let number = flow.title.rsplit(": ").next().unwrap();
    number.replace('\u{202F}', "").parse().unwrap()
}

/// What a reader trusts: heights in proportion, flows that touch their bars, side by side and inside them.
fn assert_to_scale(source: &str) -> String {
    let svg = drawn(source).unwrap_or_else(|problem| panic!("{problem}"));
    let (bars, flows) = (bars(&svg), flows(&svg));
    let largest = flows.iter().max_by(|a, b| quantity(a).total_cmp(&quantity(b))).unwrap();
    let scale = largest.heights.0 / quantity(largest);
    for flow in &flows {
        let expected = (scale * quantity(flow)).max(1.0);
        for height in [flow.heights.0, flow.heights.1] {
            assert!((height - expected).abs() < 0.05 + 0.001 * expected, "{flow:?} is not to scale\n{source}");
        }
        assert!(flow.to.0 > flow.from.0, "{flow:?} goes to the right\n{source}");
    }
    let mut ends = 0;
    for bar in &bars {
        let sides = [
            flows
                .iter()
                .filter(|flow| flow.from.0 == bar.left + 16.0)
                .map(|flow| (flow.from.1, flow.heights.0))
                .collect(),
            flows.iter().filter(|flow| flow.to.0 == bar.left).map(|flow| (flow.to.1, flow.heights.1)).collect(),
        ];
        let mut highest: f64 = 0.0;
        for side in sides {
            let mut own: Vec<(f64, f64)> = side;
            own.retain(|(top, _)| *top > bar.top - 0.05 && *top < bar.top + bar.height - 0.0005);
            // By their middles: a flow drawn higher than its share can start or end with its neighbour.
            own.sort_by(|a, b| (a.0 + a.1 / 2.0).total_cmp(&(b.0 + b.1 / 2.0)));
            ends += own.len();
            let mut next = bar.top;
            for &(top, height) in &own {
                // Flows under one pixel are drawn a little higher than their place.
                assert!(
                    (top - next).abs() < 1.1,
                    "a flow does not follow the one above it on {bar:?}: {own:?}\n{source}"
                );
                next = top + height;
            }
            highest = highest.max(next - bar.top);
        }
        assert!((highest - bar.height).abs() < 1.1, "{bar:?} is as high as its flows, {highest}\n{source}");
    }
    assert_eq!(ends, 2 * flows.len(), "each flow starts and ends on a bar\n{source}");
    for (index, a) in bars.iter().enumerate() {
        for b in bars[..index].iter().filter(|b| b.left == a.left) {
            let gap = (a.top - b.top - b.height).max(b.top - a.top - a.height);
            assert!(gap > 71.9, "{a:?} is too close to {b:?}\n{source}");
        }
    }
    assert_quantified(&svg, &bars, &flows, source);
    svg
}

/// A flow thick enough for a text has its quantity inside, against its start. The one that makes the whole total of its
/// source leaves it to this total.
fn assert_quantified(svg: &str, bars: &[Bar], flows: &[Flow], source: &str) {
    let texts = texts(svg).1;
    for flow in flows.iter().filter(|flow| flow.heights.0 >= 24.0) {
        let (x, middle) = (flow.from.0, flow.from.1 + flow.heights.0 / 2.0);
        let written = texts.iter().find(|text| {
            let (left, center) = (f64::from(text.area.left()), f64::from(text.area.top() + text.area.bottom()) / 2.0);
            (x..x + 16.0).contains(&left) && (center - middle).abs() < 4.0
        });
        let is_source =
            |bar: &&Bar| bar.left + 16.0 == x && (bar.top - 0.05..bar.top + bar.height).contains(&flow.from.1);
        let is_whole = bars.iter().find(is_source).unwrap().height < flow.heights.0 + 0.05;
        match written {
            Some(text) if !is_whole => {
                let quantity = flow.title.rsplit(": ").next().unwrap();
                assert!(text.content.starts_with(quantity), "`{}` is on {flow:?}\n{source}", text.content);
            }
            _ => assert!(is_whole, "nothing is written on {flow:?}\n{source}"),
        }
    }
}

#[test]
fn a_thin_flow_is_interrupted_by_its_quantity() {
    let mut source = "sankey \"T\"\nnode all\nnode most\nall -> most 900\n".to_owned();
    for i in 0..8 {
        let _ = writeln!(source, "node n{i}\nall -> n{i} {}", 2 + i);
    }
    let written: Vec<String> = texts(&assert_to_scale(&source)).1.into_iter().map(|text| text.content).collect();
    for quantity in 2..10 {
        // The total of its target has the same number.
        let count = written.iter().filter(|text| **text == quantity.to_string()).count();
        assert_eq!(count, 2, "{quantity} is not in {written:?}");
    }
}

#[test]
fn what_is_written_is_drawn() {
    let svg = assert_to_scale(
        "sankey \"Costs\" [unit: \"k€\"]\nstage teams {\nnode product\nnode data\n}\nstage services \"Cloud services\" {\n\
         node compute [highlight]\nnode storage\n}\nproduct -> compute 46\ndata -> compute 12.25\ndata -> storage 1200000",
    );
    let written: Vec<String> = texts(&svg).1.into_iter().map(|text| text.content).collect();
    for text in ["Teams", "Cloud services", "Product", "46\u{A0}k€", "58.25\u{A0}k€", "1\u{202F}200\u{202F}000\u{A0}k€"]
    {
        assert!(written.iter().any(|other| other == text), "`{text}` is not in {written:?}");
    }
    assert!(written.iter().any(|text| text == "12.25\u{A0}k€"), "a flow has the unit of the totals: {written:?}");
    let titles: Vec<String> = flows(&svg).into_iter().map(|flow| flow.title).collect();
    assert!(titles.contains(&"Data → Compute: 12.25".to_owned()), "{titles:?}");
}

/// The stage of each bar, from the left.
fn columns(svg: &str) -> Vec<usize> {
    let bars = bars(svg);
    let mut lefts: Vec<f64> = bars.iter().map(|bar| bar.left).collect();
    lefts.dedup();
    bars.iter().map(|bar| lefts.iter().position(|left| *left == bar.left).unwrap()).collect()
}

#[test]
fn a_node_without_a_stage_comes_after_what_leads_to_it() {
    let svg = assert_to_scale("sankey \"T\"\nnode a\nnode b\nnode c\nnode d\na -> d 5\na -> b 3\nb -> c 3\nc -> d 3");
    assert_eq!(columns(&svg), [0, 1, 2, 3]);
    // With stages, the author decides.
    let source = "sankey \"T\"\nstage x {\nnode a\n}\nstage y {\nnode b\nnode c\n}\na -> b 1\na -> c 1";
    assert_eq!(columns(&assert_to_scale(source)), [0, 1, 1]);
}

/// The places where the bands of two flows go through each other.
fn crossings(svg: &str) -> usize {
    let flows = flows(svg);
    let is_crossed = |a: &Flow, b: &Flow| {
        a.from.0 == b.from.0 && a.to.0 == b.to.0 && (a.from.1 - b.from.1) * (a.to.1 - b.to.1) < 0.0
    };
    (0..flows.len()).map(|a| (0..a).filter(|&b| is_crossed(&flows[a], &flows[b])).count()).sum()
}

#[test]
fn the_order_avoids_the_crossings() {
    // Written upside down: every flow would cross the others.
    let source = "sankey \"T\"\nstage x {\nnode a\nnode b\nnode c\n}\nstage y {\nnode f\nnode e\nnode d\n}\n\
                  a -> d 5\nb -> e 6\nc -> f 7";
    let svg = assert_to_scale(source);
    assert_eq!(crossings(&svg), 0);
    // When a crossing cannot be avoided, the thinnest flows make it.
    let source = "sankey \"T\"\nstage x {\nnode a\nnode b\n}\nstage y {\nnode c\nnode d\n}\n\
                  a -> c 1\na -> d 90\nb -> c 80\nb -> d 2";
    let svg = assert_to_scale(source);
    let flows = flows(&svg);
    let of = |title: &str| flows.iter().find(|flow| flow.title.starts_with(title)).unwrap();
    let (large, other) = (of("A → D"), of("B → C"));
    assert!((large.from.1 - other.from.1) * (large.to.1 - other.to.1) > 0.0, "{flows:?}");
    // On a bar, the flows follow the order of the nodes at their other end, not the one of the source.
    let source = "sankey \"T\"\nstage x {\nnode a\nnode b\n}\nstage y {\nnode c\n}\nb -> c 3\na -> c 2";
    assert_eq!(crossings(&assert_to_scale(source)), 0);
    let source = "sankey \"T\"\nstage x {\nnode a\n}\nstage y {\nnode b\nnode c\n}\na -> c 3\na -> b 2";
    assert_eq!(crossings(&assert_to_scale(source)), 0);
    // Without a reason to change it, the order of the source is kept.
    let source = "sankey \"T\"\nnode a\nnode b\nnode c\nnode d\na -> b 1\na -> c 2\na -> d 3";
    let titles: Vec<_> = texts(&assert_to_scale(source)).1.into_iter().map(|text| text.content).collect();
    let place = |name: &str| titles.iter().position(|title| title == name).unwrap();
    assert!(place("B") < place("C") && place("C") < place("D"));
}

#[test]
fn a_lone_flow_is_level() {
    let svg = assert_to_scale("sankey \"T\"\nnode a\nnode b\na -> b 0.000001");
    let flow = &flows(&svg)[0];
    assert_eq!((flow.from.1, flow.heights), (flow.to.1, (160.0, 160.0)));
}

#[test]
fn a_flow_past_two_stages_goes_through_none_of_their_nodes() {
    let source = "sankey \"T\"\nnode a\nnode b\nnode c\nnode d\nnode e \"A name that takes some place above its bar\"\n\
                  a -> b 40\nb -> c 40\nc -> d 40\na -> d 30\na -> e 10\ne -> c 10";
    assert_to_scale(source);
}

#[test]
fn long_names_take_their_place() {
    let long = "Everything that the regional offices order from their local suppliers during the year";
    let word = "Internationalisierungsbeauftragtenversammlung";
    for name in [long, word] {
        assert_to_scale(&format!(
            "sankey \"{long}\" [unit: \"thousands of euros\", subtitle: \"{long}\"]\n\
             stage x \"{long}\" {{\nnode a \"{name}\"\n}}\nstage y \"{name}\" {{\nnode b \"{name}\"\nnode c \"{name}\"\n}}\n\
             stage z {{\nnode d \"{name}\"\n}}\na -> b 1234567\na -> c 3\nb -> d 1234567\nc -> d 3"
        ));
    }
}

#[test]
fn a_chain_and_a_crowd_can_be_read() {
    let mut chain = "sankey \"T\"\nnode n0 \"Step 0\"\n".to_owned();
    for i in 1..20 {
        let _ = writeln!(chain, "node n{i} \"Step {i}\"\nn{} -> n{i} 10", i - 1);
    }
    assert_to_scale(&chain);
    let mut crowd = "sankey \"T\"\nnode all\n".to_owned();
    for i in 0..40 {
        let _ = writeln!(crowd, "node n{i} \"Department {i}\"\nall -> n{i} {}", 1 + i * i);
    }
    assert_to_scale(&crowd);
}

const TITLES: [&str; 8] = [
    "Compute",
    "Data",
    "Managed databases",
    "Heating, ventilation and air conditioning",
    "Space heating",
    "Production",
    "Losses",
    "Everything that no other category holds",
];

/// Flows of very different sizes between up to 6 stages, some of which are skipped.
fn random_sankey(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 11);
    let stages = 2 + random.below(5);
    let has_stages = random.below(3) > 0;
    let options = random.pick(&["", " [unit: \"k€\"]", " [subtitle: \"In tonnes\", theme: dark]"]);
    let mut source = format!("sankey \"Random {seed}\"{options}\n");
    let mut nodes: Vec<Vec<String>> = Vec::new();
    for stage in 0..stages {
        let names: Vec<String> = (0..1 + random.below(6)).map(|node| format!("n{stage}-{node}")).collect();
        if has_stages {
            let _ = writeln!(source, "stage s{stage} {{");
        }
        for (at, name) in names.iter().enumerate() {
            let highlight = if (stage, at) == (seed as usize % 3, 0) { " [highlight]" } else { "" };
            let _ = writeln!(source, "node {name} \"{}\"{highlight}", random.pick(&TITLES));
        }
        if has_stages {
            source.push_str("}\n");
        }
        nodes.push(names);
    }
    let mut joined = BTreeSet::new();
    for stage in 1..stages {
        for name in &nodes[stage] {
            let from = if random.below(4) == 0 { random.below(stage) } else { stage - 1 };
            joined.insert((nodes[from][random.below(nodes[from].len())].clone(), name.clone()));
        }
        for name in &nodes[stage - 1] {
            let to = if random.below(4) == 0 { stage + random.below(stages - stage) } else { stage };
            joined.insert((name.clone(), nodes[to][random.below(nodes[to].len())].clone()));
        }
    }
    for (from, to) in joined {
        let quantity = match random.below(5) {
            0 => format!("0.{}", 1 + random.below(99)),
            1 => format!("{}", 1000 * (1 + random.below(30))),
            _ => format!("{}", 1 + random.below(400)),
        };
        let _ = writeln!(source, "{from} -> {to} {quantity}");
    }
    source
}

/// The seeds are shared between several tests so that they run side by side.
macro_rules! seeds {
    ($($name:ident: $seeds:expr),* $(,)?) => {
        $(#[test] fn $name() { $seeds.for_each(|seed| { assert_to_scale(&random_sankey(seed)); }); })*
    };
}

seeds! {
    random_sankeys_0: 0..50,
    random_sankeys_1: 50..100,
    random_sankeys_2: 100..150,
    random_sankeys_3: 150..200,
}

#[test]
fn the_same_source_gives_the_same_bytes() {
    (0..10).for_each(|seed| assert_eq!(svg(&random_sankey(seed)), svg(&random_sankey(seed))));
}
