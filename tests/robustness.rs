//! Compiles random graphs. The compiler audits its own output, so a success means a clean drawing.

use std::fmt::Write;
use std::path::Path;

use trame::{Options, compile};

const TITLES: [&str; 8] = [
    "API",
    "Order service",
    "Identity provider",
    "Curated marts",
    "Quality checks",
    "Web",
    "Notification center",
    "Ledger",
];
const SUBTITLES: [&str; 5] =
    ["", "PostgreSQL", "validates and prices", "a new candidate on every fix", "one per domain"];
const LABELS: [&str; 6] = ["", "", "writes", "POST /orders", "302 to the provider", "yes"];
/// A kind of diagram, and the elements it can hold.
const KINDS: [(&str, &[&str]); 4] = [
    ("architecture", &["service", "service", "store", "queue", "person", "external"]),
    ("architecture", &["service", "service", "store", "queue", "person", "external"]),
    ("flowchart", &["step", "step", "step", "decision", "event", "store"]),
    ("aws", &["service", "service", "service", "person"]),
];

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

/// A connected graph with a few extra links, some of them backwards, and sometimes a group.
fn random_graph(seed: u64) -> String {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 1);
    let count = 3 + random.below(10);
    let grouped = if random.below(2) == 0 { 0 } else { 2 + random.below(count - 2) };
    let style = if random.below(3) == 0 { "curved" } else { "orthogonal" };
    let (kind, roles) = KINDS[random.below(KINDS.len())];
    let mut source = format!("{kind} \"Random {seed}\" [links: {style}]\n");
    for node in 0..count {
        if grouped > 0 && node == 1 {
            source.push_str("group g \"Shared platform\" {\n");
        }
        let (role, title, subtitle) = (random.pick(roles), random.pick(&TITLES), random.pick(&SUBTITLES));
        let icon = if kind == "aws" { ", icon: aws/lambda" } else { "" };
        let _ = writeln!(source, "{role} n{node} \"{title}\" [description: \"{subtitle}\"{icon}]");
        if grouped > 0 && node == grouped.min(count - 1) {
            source.push_str("}\n");
        }
    }
    let mut links = std::collections::BTreeSet::new();
    for node in 1..count {
        links.insert((random.below(node), node));
    }
    for _ in 0..random.below(count / 2 + 1) {
        let (a, b) = (random.below(count), random.below(count));
        if a != b {
            links.insert((a, b));
        }
    }
    for (a, b) in links {
        let arrow = random.pick(&["->", "->", "..>", "<->"]);
        let _ = writeln!(source, "n{a} {arrow} n{b} \"{}\"", random.pick(&LABELS));
    }
    source
}

/// The same graphs, with a number on each step or on each link. Every link then has something beside it.
fn random_numbers(seed: u64) -> String {
    let source = random_graph(seed + 500);
    let has_numbers = !source.starts_with("flowchart") || source.contains("\nstep ");
    if has_numbers { source.replacen("[", "[numbered, ", 1) } else { source }
}

/// A data model: tables of every size, some without fields, relations of every count, some with themselves.
fn random_model(seed: u64) -> String {
    const COUNTS: [&str; 4] = ["1", "0..1", "*", "1..*"];
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 7);
    let count = 2 + random.below(11);
    let grouped = if random.below(2) == 0 { 0 } else { 1 + random.below(count - 1) };
    let is_conceptual = random.below(4) == 0;
    let mut source = format!("entities \"Random {seed}\"\n");
    let mut relations = String::new();
    for node in 0..count {
        if grouped > 0 && node == 1 {
            source.push_str("group g \"Billing\" {\n");
        }
        if is_conceptual || random.below(6) == 0 {
            let _ = writeln!(source, "entity n{node}");
        } else {
            let _ = writeln!(source, "entity n{node} {{\nid uuid [key]");
            for field in 0..random.below(8) {
                let kind = random.pick(&["text", "numeric(12,2)", "timestamptz", ""]);
                let _ = writeln!(source, "field_{field} {kind} {}", random.pick(&["", "", "[unique]", "[null]"]));
            }
            if random.below(5) == 0 {
                let _ = writeln!(source, "parent_id uuid [null, ref: n{node}]");
            }
            if node > 0 {
                let target = random.below(node);
                let _ = writeln!(
                    source,
                    "owner_id uuid [ref: n{target}, label: \"{}\"]",
                    random.pick(&["", "owns", "is part of"])
                );
            }
            source.push_str("}\n");
        }
        if grouped > 0 && node == grouped {
            source.push_str("}\n");
        }
        if node > 0 && (is_conceptual || random.below(4) == 0) {
            let (a, b) = (random.pick(&COUNTS), random.pick(&COUNTS));
            let _ =
                writeln!(relations, "n{} {a} -- {b} n{node} \"{}\"", random.below(node), random.pick(&["", "places"]));
        }
    }
    source + &relations
}

/// The seeds are shared between several tests so that they run side by side.
fn compile_seeds(write: fn(u64) -> String, seeds: std::ops::Range<u64>) {
    let failures: Vec<String> = seeds
        .filter_map(|seed| {
            let source = write(seed);
            let error = compile(&source, Path::new("."), &Options::default()).err()?;
            Some(format!("{}\n{source}", error.render("random.trame", &source)))
        })
        .collect();
    assert!(failures.is_empty(), "{} graphs failed\n{}", failures.len(), failures.join("\n"));
}

macro_rules! seeds {
    ($($name:ident: $write:ident $seeds:expr),* $(,)?) => {
        $(#[test] fn $name() { compile_seeds($write, $seeds); })*
    };
}

seeds! {
    random_numbers_0: random_numbers 0..12,
    random_numbers_1: random_numbers 12..24,
    random_numbers_2: random_numbers 24..36,
    random_graphs_0: random_graph 0..20,
    random_graphs_1: random_graph 20..40,
    random_graphs_2: random_graph 40..60,
    random_graphs_3: random_graph 60..80,
    random_graphs_4: random_graph 80..100,
    random_graphs_5: random_graph 100..120,
    random_models_0: random_model 0..30,
    random_models_1: random_model 30..60,
}
