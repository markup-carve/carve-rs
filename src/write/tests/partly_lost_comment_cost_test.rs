use super::*;

const TABLES: usize = 20;

/// The losses read to take those of the comments back, in the write of `TABLES` tables, each with a loss behind the line
/// comment `comment`, by a writer that holds `held` losses of other nodes.
fn losses_read(comment: &str, held: usize) -> usize {
    let table = serde_json::json!({"type": "table", "columns": [{"type": "table_column"}], "children": [
        {"type": "comment", "form": "line", "value": comment},
        {"type": "table_body", "children": [{"type": "table_row", "children": [
            {"type": "table_cell", "header": false, "children": [
                {"type": "cell_paragraph", "children": [{"type": "soft_break"}]}]}]}]},
    ]});
    let doc = serde_json::json!({"type": "document", "children": vec![table; TABLES]});
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    let loss = crate::write::state::Loss {
        code: "structure-unspellable",
        message: String::new(),
        node: None,
        step: None,
        at: None,
        holds_fallback: false,
    };
    w.sp.losses = vec![loss; held];
    let before = LOSSES_READ.get();
    write_document(&mut w, V::Json(&doc));
    // Each table loses its comment and its break.
    assert_eq!(w.sp.losses.len(), held + 2 * TABLES);
    LOSSES_READ.get() - before
}

/// The blank behind `z ` is a loss of its own, which the loss of the whole comment takes back. That must not read the
/// losses of the tables before.
#[test]
fn taking_back_the_loss_of_a_comment_reads_no_earlier_losses() {
    for comment in ["z", "z "] {
        let read = losses_read(comment, 0);
        assert!((TABLES..=4 * TABLES).contains(&read), "{comment:?}: {read}");
        assert_eq!(losses_read(comment, 1000), read, "{comment:?}");
    }
}
