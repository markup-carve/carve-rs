//! One long line of each opener passes the inline pass in time.

use crate::serial;
use carve::ast::owned::Node;
use carve::inline::{ContentKind, InlineEnv, Join, Piece, Scratch, parse};
use carve::source::Source;
use std::collections::HashSet;

fn run(line: &str) -> Vec<Node> {
    let env = InlineEnv {
        src: &Source::new(line),
        arena: &carve::Arena::new(),
        link_keys: &HashSet::new(),
        abbreviations: &[],
        kind: ContentKind::Paragraph,
        hard_breaks: false,
    };
    let piece = Piece {
        start: 0,
        end: line.len(),
        join: Join::Line,
    };
    parse(&env, &[piece], &mut Scratch::default())
        .iter()
        .map(carve::ast::Node::owned)
        .collect()
}

#[test]
fn pathological_inputs_stay_linear() {
    let _serial = serial();
    let big: usize = std::env::var("BIG")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20_000);
    let pats: Vec<String> = std::env::var("PATS").map_or_else(
        |_| {
            [
                "[", "[^a ", "*a ", "{%", "{#", "`", "<a", "{k=\"", "](", "][", "/a/b", ":a[",
                "^[", "{*", "*}", "</#c]",
            ]
            .iter()
            .map(|s| (*s).to_string())
            .collect()
        },
        |v| v.split(',').map(String::from).collect(),
    );
    for pat in &pats {
        let input = pat.repeat(big);
        let t = std::time::Instant::now();
        let _ = run(&input);
        eprintln!("{pat}: {:?}", t.elapsed());
        assert!(t.elapsed().as_secs() < 2, "{pat}: {:?}", t.elapsed());
    }
}
