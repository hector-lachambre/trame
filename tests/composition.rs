//! What the composition of a graph promises to its reader, on small random sources.

mod common;

use std::fmt::Write;
use std::ops::Range;
use std::path::Path;

use common::{Random, spans, texts};
use trame::{Options, compile, grid};

/// The rows and the columns of one element.
fn place(grid: &str, name: &str) -> (Range<usize>, Range<usize>) {
    let (rows, columns) = spans(grid, &[&[name]]);
    (rows[0].clone(), columns[0].clone())
}

fn composed(source: &str) -> String {
    grid(source, &Options::default()).unwrap_or_else(|error| panic!("{}", error.render("test.trame", source)))
}

/// A decision, two to four branches of one to three steps, and one end.
fn random_branches(seed: u64) -> (String, Vec<String>) {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let mut elements = String::from("event asked\ndecision kind \"Which kind?\"\nevent closed\n");
    let mut links = String::from("asked -> kind\n");
    let mut last = Vec::new();
    for branch in 0..2 + random.below(3) {
        let mut from = "kind".to_owned();
        for step in 0..1 + random.below(3) {
            let name = format!("s{branch}{step}");
            let _ =
                writeln!(elements, "step {name} \"{}\"", random.pick(&["Reply", "Send the parcel again", "Archive"]));
            let _ = writeln!(links, "{from} -> {name}");
            from = name;
        }
        let _ = writeln!(links, "{from} -> closed");
        last.push(from);
    }
    (format!("flowchart \"Random {seed}\"\n{elements}{links}"), last)
}

#[test]
fn a_shared_end_stands_after_its_branches() {
    for seed in 0..16 {
        let (source, last) = random_branches(seed);
        let grid = composed(&source);
        let (row, column) = place(&grid, "closed");
        let branches: Vec<_> = last.iter().map(|name| place(&grid, name)).collect();
        let is_below = branches.iter().all(|(rows, _)| rows.end <= row.start);
        let is_after = branches.iter().all(|(_, columns)| columns.end <= column.start);
        assert!(is_below || is_after, "{source}{grid}");
    }
}

/// Services that call each other in turn, sometimes with an answer to one that is already known.
fn random_calls(seed: u64) -> (String, Vec<(usize, usize)>) {
    let random = &mut Random(seed.wrapping_mul(0x9E37_79B9) + 3);
    let count = 4 + random.below(4);
    let mut source = format!("architecture \"Random {seed}\" [numbered]\n");
    for node in 0..count {
        let role = random.pick(&["service", "service", "store", "queue"]);
        let _ = writeln!(source, "{role} n{node} \"{}\"", random.pick(&["Gateway", "Stock", "Order history"]));
    }
    let mut calls = Vec::new();
    for node in 1..count {
        let from = if random.below(3) == 0 { random.below(node) } else { node - 1 };
        let _ = writeln!(source, "n{from} -> n{node}");
        calls.push((from, node));
        if random.below(4) == 0 {
            let _ = writeln!(source, "n{node} -> n{}", random.below(node));
        }
    }
    (source, calls)
}

#[test]
fn numbered_links_follow_the_reading_direction() {
    for seed in 0..16 {
        let (source, calls) = random_calls(seed);
        let grid = composed(&source);
        for (from, to) in calls {
            let ((rows, columns), (next_rows, next_columns)) =
                (place(&grid, &format!("n{from}")), place(&grid, &format!("n{to}")));
            let is_back = next_rows.start < rows.end && next_columns.start < columns.end;
            let is_apart = next_rows.end <= rows.start || next_columns.end <= columns.start;
            assert!(!(is_back && is_apart), "n{from} -> n{to} goes back\n{source}{grid}");
        }
    }
}

#[test]
fn a_cylinder_keeps_its_shape() {
    let source = "architecture \"Photos\"
person phone
service api
store originals
queue uploads
service resizer
store catalogue
phone -> api \"request an address\"
phone -> originals \"send the file\"
originals ..> uploads \"file received\"
uploads ..> resizer
resizer -> originals \"write the thumbnails\"
resizer -> catalogue \"record\"
";
    let grid = composed(source);
    for name in ["originals", "uploads", "catalogue"] {
        assert_eq!(place(&grid, name).1.len(), 1, "{grid}");
    }
}

/// The triangle of a verb, as the box around it.
fn triangles(svg: &str) -> Vec<(f64, f64)> {
    let is_triangle = |data: &&str| data.starts_with('M') && data.ends_with('Z') && data.matches('L').count() == 2;
    let paths = svg.lines().filter(|line| line.starts_with("<path")).filter_map(|line| line.split('"').nth(1));
    let boxed = |data: &str| {
        let numbers: Vec<f64> = data.split(['M', 'L', 'Z', ' ']).filter_map(|number| number.parse().ok()).collect();
        (
            numbers.iter().step_by(2).copied().fold(f64::MAX, f64::min),
            numbers.iter().skip(1).step_by(2).sum::<f64>() / 3.0,
        )
    };
    paths.filter(is_triangle).map(boxed).collect()
}

#[test]
fn the_triangle_comes_after_the_verb() {
    let source = "entities \"Deliveries\"
entity region
entity warehouse
entity shelf
entity parcel
region 1 -- * warehouse \"holds\"
warehouse 1 -- * region \"supplies\"
shelf 1 -- * warehouse \"stands in\"
parcel * -- 1 shelf \"is on\"
parcel * -- 1 region \"leaves for\"
region 1 -- * parcel \"receives\"
";
    let svg = compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let found = triangles(&svg);
    assert!(found.len() > 2, "{found:?}");
    let verbs = texts(&svg).1;
    for (left, height) in found {
        let is_verb = |text: &common::Text| {
            let gap = left - f64::from(text.area.right());
            (0.0..8.0).contains(&gap) && f64::from(text.area.top()) < height && height < f64::from(text.area.bottom())
        };
        assert!(verbs.iter().any(is_verb), "no verb before the triangle at {left}, {height}");
    }
}

/// The arrowheads, with the direction they point to in degrees.
fn arrowheads(svg: &str) -> Vec<(f64, f64, f64)> {
    let numbers = |line: &str| -> Option<Vec<f64>> {
        let (_, transform) = line.split_once("transform=\"translate(")?;
        let transform = transform.split_once(")\"")?.0;
        transform
            .split([' ', ')', '('])
            .filter(|word| *word != "rotate" && !word.is_empty())
            .map(|n| n.parse().ok())
            .collect()
    };
    let placed = svg.lines().filter(|line| line.starts_with("<path")).filter_map(numbers);
    placed.filter(|numbers| numbers.len() == 3).map(|numbers| (numbers[0], numbers[1], numbers[2])).collect()
}

#[test]
fn alike_elements_are_reached_by_the_same_side() {
    let source = "architecture \"Sign-in\"
person employee
group tools {
  service wiki
  service tickets
  service payroll
}
service idp [highlight]
store directory
store wiki-users
store ticket-users
employee -> wiki, tickets, payroll
wiki -> wiki-users
tickets -> ticket-users
wiki -> idp \"OIDC\"
tickets -> idp \"OIDC\"
payroll -> directory \"LDAP\"
payroll -> idp \"OIDC\"
idp -> directory \"synchronises\"
";
    let svg = compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let titles = texts(&svg).1;
    let is_reached = |title: &str, towards: f64| {
        let area = titles.iter().find(|text| text.content == title).expect("the element is drawn").area;
        let (x, y) = (f64::from(area.left() + area.right()) / 2.0, f64::from(area.top() + area.bottom()) / 2.0);
        arrowheads(&svg).iter().any(|&(tip_x, tip_y, angle)| {
            let (sin, cos) = angle.to_radians().sin_cos();
            let ahead = (x - tip_x) * cos + (y - tip_y) * sin;
            angle == towards && (0.0..160.0).contains(&ahead) && ((x - tip_x) * sin - (y - tip_y) * cos).abs() < 160.0
        })
    };
    let is_shared = |towards: f64| ["Wiki", "Tickets", "Payroll"].iter().all(|title| is_reached(title, towards));
    assert!([0.0, 90.0, 180.0, -90.0].into_iter().any(is_shared), "{svg}");
}

#[test]
fn a_round_trip_with_a_decision_goes_around_nothing() {
    let source = "swimlane \"Expense claim\"
lane employee {
  step submit \"Submit the claim\"
  step correct \"Correct the claim\"
}
lane manager {
  decision approve \"Within budget?\"
}
lane finance {
  step pay \"Pay the claim\"
}
submit -> approve
approve -> pay \"yes\"
approve -> correct \"no\"
correct -> approve
";
    let svg = compile(source, Path::new("."), &Options::default()).unwrap().svg;
    let titles = texts(&svg).1;
    let area = |title: &str| titles.iter().find(|text| text.content == title).expect("the element is drawn").area;
    let (decision, correction) = (area("Within budget?"), area("Correct the claim"));
    assert!(correction.left() > decision.right());
    // The way back arrives by the side where the correction is.
    let is_way_back = |&(x, _, angle): &(f64, f64, f64)| angle == 180.0 && x > f64::from(decision.right());
    assert!(arrowheads(&svg).iter().any(is_way_back), "{svg}");
}
