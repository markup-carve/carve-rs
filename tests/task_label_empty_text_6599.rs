//! C2-H-032: every direct paragraph or heading contributes a position to the
//! task label, even when its plain text is empty.
use carve::options::Options;

#[test]
fn empty_direct_paragraphs_keep_their_joining_spaces() {
    let cases = [
        ("- [x] ^[]\n\n  b\n", "aria-label=\" b\""),
        ("- [x] }\n\n  []{c}\n", "aria-label=\"} \""),
        ("- [ ] ![](k.png)\n\n      a\n", "aria-label=\" a\""),
        (
            "- [ ] ![](i.png)\n\n  ![](k.png)![](i.png)\n",
            "aria-label=\" \"",
        ),
    ];
    for (input, expected) in cases {
        let html = carve::render(input, &Options::default());
        assert!(html.contains(expected), "{input:?}: {html}");
    }
}

#[test]
fn no_eligible_children_or_only_one_empty_child_has_no_label() {
    for input in ["- [ ] ```\n  x\n  ```\n", "- [ ] ![](k.png)\n"] {
        let html = carve::render(input, &Options::default());
        assert!(!html.contains("aria-label="), "{input:?}: {html}");
    }
}
