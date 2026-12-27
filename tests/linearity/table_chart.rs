//! C2-X-091: a chart costs time linear in the cells and the number of its tables.

use crate::serial;
use carve::api::extensions::{TableChartOptions, table_chart};
use carve::api::{Carve, RenderOptions};
use std::time::{Duration, Instant};

const SIZES: [usize; 3] = [500, 1000, 2000];

fn rows(count: usize) -> String {
    format!(
        "{{chart=bar}}\n|= a |= b |= c |\n{}",
        "| x | 1 | 2 |\n".repeat(count)
    )
}

fn columns(count: usize) -> String {
    let line = |cell: &str| format!("|{}\n", cell.repeat(count));
    format!("{{chart=bar}}\n{}{}", line("= h |"), line(" 1 |").repeat(2))
}

fn drawn(count: usize) -> String {
    "{chart=bar}\n|= a |= b |\n| x | 1 |\n\n".repeat(count)
}

fn kept(count: usize) -> String {
    "{chart=bar}\n|= a |= b |\n| x | no |\n\n".repeat(count)
}

fn time_of(carve: &Carve, source: &str) -> Duration {
    (0..5)
        .map(|_| {
            let start = Instant::now();
            let html = carve.render(source, &RenderOptions::default());
            std::hint::black_box(html).unwrap();
            start.elapsed()
        })
        .min()
        .unwrap_or_default()
}

fn assert_linear(name: &str, shape: impl Fn(usize) -> String) {
    let _serial = serial();
    let mut carve = Carve::new();
    carve
        .register(table_chart(TableChartOptions::default()))
        .unwrap();
    let sources = SIZES.map(shape);
    let ratios = || {
        let times = sources.each_ref().map(|source| time_of(&carve, source));
        println!("{name} {SIZES:?}: {times:.1?}");
        [(0, 1), (1, 2)].map(|(a, b)| times[b].as_secs_f64() / times[a].as_secs_f64())
    };
    let is_linear = |ratios: [f64; 2]| ratios.iter().all(|&ratio| ratio < 3.0);
    assert!(
        is_linear(ratios()) || is_linear(ratios()),
        "{name}: more than three times as long for twice the input"
    );
}

#[test]
fn a_chart_is_linear_in_its_cells() {
    assert_linear("rows", rows);
    assert_linear("columns", columns);
}

#[test]
fn charts_and_kept_tables_are_linear_in_their_number() {
    assert_linear("drawn tables", drawn);
    assert_linear("kept tables", kept);
}
