use super::*;

/// The line of carve-rs#6214: repeated, its collapsed references nest one level deeper every few lines.
const LINE: &str = "^[[^[^[]][]^[\\][\\^a](u)\\^[a]\n";

/// Calls `read` with a writer inside the budget of C2-W-133 and the tree of `lines` lines, the source left out.
fn with_tree<R>(lines: usize, read: impl for<'t> FnOnce(&mut Writer<'t>, V<'t>) -> R) -> R {
    let src = LINE.repeat(lines);
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = repair_budget(src.len());
    writer.work_cap = writer.work_limit;
    read(&mut writer, V::Doc(&doc))
}

/// carve-rs#6214: a spelling that a reference already had is not folded and compared again.
#[test]
fn a_nested_reference_folds_each_form_once() {
    let (first, again) = with_tree(137, |w, doc| {
        let mut folded = || {
            let before = FOLDED_CHARS.with(std::cell::Cell::get);
            blocks::write_blocks(w, children(doc), "", 0, false);
            FOLDED_CHARS.with(std::cell::Cell::get) - before
        };
        (folded(), folded())
    });
    assert!(first > 0);
    assert_eq!(again, 0);
}

/// carve-rs#6214: an answer that is already known draws nothing on the budget of C2-W-133.
#[test]
fn known_answers_leave_the_repair_budget_alone() {
    with_tree(137, |w, doc| {
        blocks::write_blocks(w, children(doc), "", 0, false);
        let work = w.work_chars;
        blocks::write_blocks(w, children(doc), "", 0, false);
        assert_eq!(w.work_chars, work);
    });
}

/// carve-rs#6214: the paragraph of 8 KB no longer spends the budget and is written.
#[test]
fn nested_collapsed_references_are_written_at_8_kb() {
    let losses = with_tree(275, |w, doc| {
        write_document(w, doc);
        w.sp.losses.iter().map(|loss| loss.code).collect::<Vec<_>>()
    });
    assert!(!losses.contains(&"writer-refused"), "{losses:?}");
}
