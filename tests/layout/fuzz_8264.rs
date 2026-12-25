#[test]
fn a_sibling_must_fit_before_the_open_paragraph_closes() {
    for depth in [197, 198, 201] {
        let source = format!("- [ ] {}x\n- [ ] \n", "> ".repeat(depth));
        let html = carve::render(&source, &carve::RenderOptions::default());
        assert_eq!(html.matches("<li").count(), if depth < 198 { 2 } else { 1 });
        assert_eq!(html.contains("x\n- [ ]</p>"), depth >= 198);
    }
}
