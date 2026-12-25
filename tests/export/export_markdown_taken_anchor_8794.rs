use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn a_numbered_anchor_skips_a_taken_one() {
    let cases = [
        (
            "= H\n\n= H-1\n\n{#z}\n= H\n\n</#z>\n",
            "# H\n\n# H-1\n\n# H\n\n[H](#h-2)\n",
        ),
        (
            "= H\n\n= H\n\n{#z}\n= H-1\n\n</#z>\n",
            "# H\n\n# H\n\n# H-1\n\n[H-1](#h-1-1)\n",
        ),
        (
            "= H\n\n= H-1\n\n= H-2\n\n{#y}\n= H\n\n{#z}\n= H\n\n</#y> </#z>\n",
            "# H\n\n# H-1\n\n# H-2\n\n# H\n\n# H\n\n[H](#h-3) [H](#h-4)\n",
        ),
        (
            "[^n]: {#z}\n  = H\n\n= H\n\n= H-1\n\nx[^n] </#z>\n",
            "# H\n\n# H-1\n\nx[^n] [H](#h-2)\n\n[^n]: # H\n",
        ),
        (
            "= !\n\n= -1\n\n{#z}\n= ?\n\n</#z>\n",
            "# !\n\n# -1\n\n# ?\n\n[?](#-2)\n",
        ),
    ];
    for (source, expected) in cases {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}
