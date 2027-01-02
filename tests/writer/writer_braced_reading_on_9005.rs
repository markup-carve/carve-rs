//! C2-W-069, C2-W-088: a pair whose content reads on past it takes the braced form, also where that parse still reports a
//! kind (carve#9005). A candidate with a freed `]` is rebuilt from the reported openers (carve#9007).

use carve::api::{Carve, FormatOptions};

fn check(source: &str, expected: &str) {
    let format = |text: &str| {
        Carve::new()
            .format(text, &FormatOptions::default())
            .unwrap()
    };
    assert_eq!(format(source), expected, "{source:?}");
    assert_eq!(format(expected), expected);
}

#[test]
fn a_pair_over_a_line_that_opens_a_block_is_braced() {
    check("[^a]: /a\n- b/\n\\--\n", "[^a]: {/a\n  \\- b/}\n  -\\-\n");
    for (source, expected) in [
        (
            "[^a]: *a\n  \\- b*\n  -\\-\n",
            "[^a]: {*a\n  \\- b*}\n  -\\-\n",
        ),
        ("- /a\n  \\- b/\n  -\\-\n", "- {/a\n  \\- b/}\n  -\\-\n"),
        (
            "[^a]: /a\n  \\- b/\n  c -\\-\n",
            "[^a]: {/a\n  \\- b/}\n  c -\\-\n",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn a_freed_bracket_does_not_join_the_bulk_candidate() {
    check(
        "^[[[[[^] %%u)]\n![[^] %% a](u)]](u)\n",
        "^[\\[[[[^\\] %% u)]\n![\\[^\\] %% a](u)]](u)\n",
    );
}
