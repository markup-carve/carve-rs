//! A kind rescue round escapes every later closer of a chain in one text node (carve#8014, carve-rs#5776).
use crate::written_source::written_as;
use carve::api::{Carve, ImportFormat, ImportOptions};
use std::time::{Duration, Instant};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

fn chain(n: usize) -> String {
    format!("^{{^{}^\n", "^}".repeat(n))
}

fn check(written: &str, expected: &str) {
    assert_eq!(written_as(written, expected), expected);
}

#[test]
fn every_closer_of_the_chain_is_escaped() {
    check(&source(&chain(8)), "{^{^\\^}^}\\^}\\^}\\^}\\^}\\^}\\^}^}\n");
}

#[test]
fn an_intermediate_round_adds_no_escape() {
    // Ruled in carve#8014: the later `{^` keeps its bare caret, which the closed-early state used to ask for.
    check(
        &source("- ,^{^^}w^}w^}^}\\^}^}w^}{^w^\\{^\n"),
        "- ,{^{^\\^}w^}w\\^}\\^}\\^}\\^}w\\^}\\{^w^}\\{^\n",
    );
}

fn time_of(input: &str) -> Duration {
    (0..3)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(source(input));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

#[test]
fn the_chain_is_linear() {
    // One round per closer made each doubling about four times as slow.
    let sizes = [250, 500, 1000];
    let ratios = || -> Vec<f64> {
        let times: Vec<f64> = sizes
            .iter()
            .map(|&n| time_of(&chain(n)).as_secs_f64())
            .collect();
        times.windows(2).map(|w| w[1] / w[0]).collect()
    };
    let first = ratios();
    if first.iter().all(|&r| r < 3.0) {
        return;
    }
    let second = ratios();
    assert!(
        second.iter().all(|&r| r < 3.0),
        "time ratios per doubling {first:.2?} and {second:.2?}, limit 3.0"
    );
}
