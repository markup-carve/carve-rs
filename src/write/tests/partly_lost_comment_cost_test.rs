use super::*;
use std::time::{Duration, Instant};

const HELD: usize = 500_000;
const TABLES: usize = 20;

/// The time of the write of `TABLES` tables, each with a loss behind the line comment `comment`, by a writer that holds
/// `HELD` losses of other nodes.
fn time_of(comment: &str) -> Duration {
    let table = serde_json::json!({"type": "table", "columns": [{"type": "table_column"}], "children": [
        {"type": "comment", "form": "line", "value": comment},
        {"type": "table_body", "children": [{"type": "table_row", "children": [
            {"type": "table_cell", "header": false, "children": [
                {"type": "cell_paragraph", "children": [{"type": "soft_break"}]}]}]}]},
    ]});
    let doc = serde_json::json!({"type": "document", "children": vec![table; TABLES]});
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    let held = crate::write::state::Loss {
        code: "structure-unspellable",
        message: String::new(),
        node: None,
        step: None,
        at: None,
        holds_fallback: false,
    };
    w.sp.losses = vec![held; HELD];
    let start = Instant::now();
    write_document(&mut w, V::Json(&doc));
    let time = start.elapsed();
    // Each table loses its comment and its break.
    assert_eq!(w.sp.losses.len(), HELD + 2 * TABLES);
    time
}

/// The blank behind `z ` is a loss of its own, which the loss of the whole comment takes back. That must not read the
/// losses of the tables before.
#[test]
fn taking_back_the_loss_of_a_comment_reads_no_earlier_losses() {
    let fastest = |comment: &str| (0..5).map(|_| time_of(comment)).min().unwrap_or_default();
    let (whole, partly) = (fastest("z"), fastest("z "));
    assert!(partly < whole * 2, "{whole:?} and {partly:?}");
}
