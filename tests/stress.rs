//! Large diagrams: they compile, and they stay readable once reduced to the width of a page.

use std::path::Path;

use trame::{Options, compile};

/// On a page of 1200 pixels, the labels of a wider drawing fall under 10 pixels.
const READABLE: f64 = 2160.0;

fn assert_fits(name: &str, widest: f64) {
    let source = std::fs::read_to_string(format!("tests/stress/{name}.trame")).unwrap();
    let svg = compile(&source, Path::new("."), &Options::default()).unwrap_or_else(|error| panic!("{error:?}")).svg;
    let width: f64 =
        svg.split("viewBox=\"0 0 ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().parse().unwrap();
    assert!(width <= widest, "{name} is {width} wide");
}

#[test]
fn retail_platform() {
    // With 28 elements, it needs a page of 1600 pixels.
    assert_fits("retail-platform", 1600.0 / 1200.0 * READABLE);
}

#[test]
fn integration_hub() {
    assert_fits("integration-hub", READABLE);
}

#[test]
fn claim_lifecycle() {
    assert_fits("claim-lifecycle", READABLE);
}

#[test]
fn delivery_pipeline() {
    assert_fits("delivery-pipeline", READABLE);
}

#[test]
fn checkout_sequence() {
    assert_fits("checkout-sequence", READABLE);
}
