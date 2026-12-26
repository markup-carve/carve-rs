//! GFM import time linear in the input where inline elements nest deeply: four
//! times the input may take at most six and a half times as long.

use crate::serial;
use carve::api::{Carve, ImportFormat, ImportOptions};
use std::time::{Duration, Instant};

const LIMIT: f64 = 6.5;

fn time_of(input: &str) -> Duration {
    let opts = ImportOptions::new(ImportFormat::Gfm);
    (0..2)
        .map(|_| {
            let t = Instant::now();
            let _ = std::hint::black_box(Carve::new().import_document(input, &opts));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

fn assert_linear(name: &str, document: impl Fn(usize) -> String) {
    let _serial = serial();
    let ratio = || {
        let [small, large] = [16 * 1024, 64 * 1024].map(|n| time_of(&document(n)).as_secs_f64());
        large / small
    };
    let first = ratio();
    if first < LIMIT {
        return;
    }
    let second = ratio();
    assert!(second < LIMIT, "{name}: {first:.2} and {second:.2}");
}

/// Half the input nests emphasis, the other half repeats `leaf` at the bottom.
fn nested(leaf: &str, size: usize) -> String {
    let depth = size / 22;
    format!(
        "{}{}x{}\n",
        "*a **b ".repeat(depth),
        leaf.repeat(size / 2 / leaf.len()),
        "** d*".repeat(depth)
    )
}

#[test]
fn nodes_below_deep_emphasis() {
    for leaf in ["[a](/o) ", "a\\\n"] {
        assert_linear(leaf, |size| nested(leaf, size));
    }
}

#[test]
fn notes_in_an_image_description() {
    assert_linear("notes", |size| {
        format!(
            "![{}](/o)\n\n[^a]: note\n",
            nested("[^a] ", size).trim_end()
        )
    });
}

/// carve-rs#6322: a definition reads no lines below it that its title does not take.
#[test]
fn link_definitions() {
    for title in ["", "\n\"t\""] {
        assert_linear("definitions", |size| {
            let one = |k| format!("[i{k}]: /u{k}{title}\n");
            format!("x\n\n{}", (0..size / 16).map(one).collect::<String>())
        });
    }
}
