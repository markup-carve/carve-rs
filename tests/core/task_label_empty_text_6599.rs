//! C2-H-032 and C2-H-174: direct text keeps its positions when it has content;
//! otherwise the task gets a localized fallback.
use carve::options::RenderOptions;

#[test]
fn empty_direct_paragraphs_keep_their_joining_spaces() {
    let cases = [
        ("- [x] ^[]\n\n  b\n", "aria-label=\" b\""),
        ("- [x] }\n\n  []{c}\n", "aria-label=\"} \""),
        ("- [ ] ![](k.png)\n\n      a\n", "aria-label=\" a\""),
        (
            "- [ ] ![](i.png)\n\n  ![](k.png)![](i.png)\n",
            "aria-label=\"Task\"",
        ),
    ];
    for (input, expected) in cases {
        let html = carve::render(input, &RenderOptions::default());
        assert!(html.contains(expected), "{input:?}: {html}");
    }
}

#[test]
fn no_eligible_children_or_only_one_empty_child_uses_fallback() {
    for input in ["- [ ] ```\n  x\n  ```\n", "- [ ] ![](k.png)\n"] {
        let html = carve::render(input, &RenderOptions::default());
        assert!(html.contains("aria-label=\"Task\""), "{input:?}: {html}");
    }
}
