#[test]
fn only_matching_markers_fit_in_the_last_slot() {
    for (first, next, matches) in [
        ("-", "*", false),
        ("-", "-", true),
        ("1.", "2)", false),
        ("1.", "2.", true),
        ("a.", "i.", true),
        ("i.", "v.", true),
        ("i.", "a.", false),
    ] {
        for quotes in 194..=199 {
            let source = format!("{first} {}x\n{next} y", "> ".repeat(quotes));
            let html = carve::render(&source, &carve::RenderOptions::default());
            assert_eq!(
                html.contains(&format!("x\n{next} y</p>")),
                quotes >= if matches { 198 } else { 197 }
            );
        }
    }
}
