use super::*;

/// The characters the repairs of `src` parse.
fn repair_work(src: &str) -> usize {
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    write_document(&mut w, V::Doc(&doc));
    w.work_chars
}

#[test]
fn a_sign_reads_a_bounded_tail_across_dash_runs() {
    let work = |count: usize| repair_work(&format!("x {}\n", "----\\>".repeat(count)));
    let (short, long) = (work(100), work(400));
    assert!(short > 0);
    assert!(long < short * 5, "{short} and {long} characters");
}
