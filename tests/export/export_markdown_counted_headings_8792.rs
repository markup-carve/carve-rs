use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn only_written_headings_count_for_anchors() {
    let cases = [
        (
            ":: term\n: = A\n\n::: figure\n= B\n\n![x](y)\n:::\n\n::: list-table\n- - one\n  - = C\n:::\n\n= A\n\n= B\n\n= C\n\n</#A> </#A-2>\n\n</#B> </#B-2>\n\n</#C> </#C-2>\n",
            "**term**\n\n# A\n\n# B\n\n![x](y)\n\n|  |  |\n| --- | --- |\n| one | C |\n\n# A\n\n# B\n\n# C\n\n[A](#a) [A](#a-1)\n\n[B](#b) [B](#b-1)\n\nC [C](#c)\n",
        ),
        (
            "::: list-table\n= H\n\n- - a\n:::\n\n= H\n\n</#H> </#H-2>\n",
            "# H\n\n- - a\n\n# H\n\n[H](#h) [H](#h-1)\n",
        ),
        (
            "::: list-table\n- - {#a}\n    = X\n:::\n\n{#a}\n= Y\n\n</#a>\n",
            "|  |\n| --- |\n| X |\n\n# Y\n\nX\n",
        ),
    ];
    for (source, expected) in cases {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}
