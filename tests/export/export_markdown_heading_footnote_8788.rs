use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn a_footnote_adds_nothing_to_the_anchor_of_its_heading() {
    let cases = [
        (
            "{#a}\n= Head[^n]\n\n{#b}\n= Other^[note]\n\n[a](#a) [b](#b)\n\n[^n]: note\n",
            "# Head[^n]\n\n# Other[^1]\n\n[a](#head) [b](#other)\n\n[^1]: note\n[^n]: note\n",
        ),
        (
            "[^p]: {#a}\n  = H\n\n[^q]: {#b}\n  = H\n\n{#c}\n= H\n\nx[^q] y[^p] </#a> </#b> </#c>\n",
            "# H\n\nx[^q] y[^p] [H](#h-1) [H](#h-2) [H](#h)\n\n[^p]: # H\n[^q]: # H\n",
        ),
        (
            "[^n]: {#a}\n  = First\n\n{#a}\n= Second\n\n[^n] </#a>\n",
            "# Second\n\n[^n] [First](#first)\n\n[^n]: # First\n",
        ),
        (
            "= Head[^n]\n\n</#Head>\n",
            "# Head\\[^n\\]\n\n[Head](#head)\n",
        ),
        (
            "x[^n]\n\n= Head *b^[note]*\n\n</#Head-b>\n\n[^n]: y\n",
            "x[^n]\n\n# Head **b[^1]**\n\n[Head b](#head-b)\n\n[^1]: note\n[^n]: y\n",
        ),
        (
            "[^n]: = H\n\n= H\n\n</#H> </#H-2>\n",
            "# H\n\n[H](#h) </#H-2>\n\n[^n]: # H\n",
        ),
    ];
    for (source, expected) in cases {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}
