use super::*;

/// The line of carve-rs#6214: repeated, its collapsed references nest one level deeper every few lines.
const LINE: &str = "^[[^[^[]][]^[\\][\\^a](u)\\^[a]\n";

/// Calls `read` with a writer without a budget and the tree of `lines` lines, the source left out.
fn with_tree<R>(lines: usize, read: impl for<'t> FnOnce(&mut Writer<'t>, V<'t>) -> R) -> R {
    let src = LINE.repeat(lines);
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    read(&mut Writer::new(&pool, false), V::Doc(&doc))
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

/// carve-rs#6214: the repairs parse about 100,000 characters here; charged for the known answers too, they came to over
/// 400,000, and at 8 KB to more than the budget.
#[test]
fn nested_references_are_written_on_the_characters_their_repairs_parse() {
    let losses = with_tree(137, |w, doc| {
        w.work_limit = 200_000;
        w.work_cap = w.work_limit;
        write_document(w, doc);
        w.sp.losses.iter().map(|loss| loss.code).collect::<Vec<_>>()
    });
    assert_eq!(losses, ["structure-unspellable"]);
}

/// carve-rs#6227: the kept candidate of the first `[\!][]` is parsed once, so the nine groups taken from the memo are
/// not charged for it: 93 characters in all, as without the memo.
#[test]
fn a_taken_group_is_not_charged_for_a_kept_candidate() {
    let src = format!("intro\n\n{}", "[\\!][]\n\n".repeat(10));
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    w.authored = Some(src.clone());
    write_document(&mut w, V::Doc(&doc));
    assert_eq!(w.work_chars, 93);
}

/// carve-rs#6214: a full cache starts over, so the forms the later rounds ask for are kept too.
#[test]
fn a_full_cache_keeps_the_later_forms() {
    let src = "[a][]\n\n[a]: /u\n";
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let reference = children(V::Doc(&doc))
        .iter()
        .next()
        .and_then(|paragraph| children(paragraph).iter().next())
        .unwrap_or(V::Doc(&doc));
    assert_eq!(
        crate::write::node::kind(reference),
        crate::ast::NodeKind::Link
    );
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    let mut folded = |content: String| {
        let before = FOLDED_CHARS.with(std::cell::Cell::get);
        inline::collapsed::collapsed_content(&mut w, reference, content, 0);
        FOLDED_CHARS.with(std::cell::Cell::get) - before
    };
    let padded = |size: usize| format!("a{}", " ".repeat(size));
    for size in 0..5 {
        folded(padded((1 << 20) + size));
    }
    assert_eq!(folded(padded((1 << 20) + 4)), 0);
}

/// carve-rs#6214: past the depth cap the kind rescue settled one level of the nest per parse of the group, 125 in all.
#[test]
fn the_levels_of_a_nest_take_a_few_rescue_rounds() {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let losses = with_tree(200, |w, doc| {
        write_document(w, doc);
        w.sp.losses.iter().map(|loss| loss.code).collect::<Vec<_>>()
    });
    let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
    assert!(parses < 60, "{parses} read-back parses");
    assert_eq!(losses, ["structure-unspellable"]);
}
