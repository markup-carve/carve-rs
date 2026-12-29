//! C2-B-175, C2-W-106: the first line of a joined table row starts behind its container prefixes.

use carve::lint::{LintOptions, lint};

fn found(source: &str, upgrade: bool) -> Vec<(&'static str, &str)> {
    let mut options = LintOptions::default();
    options.upgrade = upgrade;
    lint(source, &options)
        .into_iter()
        .filter_map(|finding| {
            let pos = finding.pos?;
            let text = source.get(pos.start_offset as usize..pos.end_offset as usize)?;
            Some((finding.code, text))
        })
        .collect()
}

#[test]
fn a_comment_between_the_lines_of_a_joined_row_is_reported_in_every_container() {
    for source in [
        "| é |\n%% c\n+ b |\n",
        "- | é |\n  %% c\n  + b |\n",
        "> 1. | é |\n>    %% c\n>    + b |\n",
        "- - | é |\n    %% c\n    + b |\n",
        ":: t\n: | é |\n  %% c\n  + b |\n",
        "x[^1]\n\n[^1]: | é |\n  %% c\n  + b |\n",
    ] {
        assert_eq!(
            found(source, false),
            [("comment-splits-table-row", "%% c")],
            "{source:?}"
        );
    }
}

#[test]
fn a_separator_row_below_a_joined_row_reads_the_first_row_without_the_marker() {
    assert_eq!(
        found("- | a |\n  + b |\n  |---|\n", false),
        [("markdown-table-separator-row", "|---|")]
    );
    for source in [
        "- | - |\n  + |\n  |---|\n",
        "x[^a+b]\n\n[^a+b]: | - |\n  + |\n  |---|\n",
        "x[^a|b]\n\n[^a|b]: | - |\n  + |\n  |--|\n",
    ] {
        assert_eq!(found(source, true), [], "{source:?}");
    }
}
