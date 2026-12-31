//! C2-W-022, C2-W-079, C2-W-088: a hard break at the end of an authored block has no blank behind its backslash
//! (carve#8960, carve#8995). C2-W-069: a mark behind a line break pairs with the pair around it (carve#8992).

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
fn the_last_hard_break_of_an_authored_block_ends_its_line() {
    let text = "^[[[^][]\\[b](u)[^][]";
    check(&format!("{text}\\ \r\n"), &format!("{text}\\\n"));
    for (start, end) in [("", "\n"), ("> ", "\n"), ("- ", "\n"), ("= ", "\n\nx\n")] {
        for blanks in [" ", "\t", "  "] {
            check(
                &format!("{start}{text}\\{blanks}{end}"),
                &format!("{start}{text}\\{end}"),
            );
        }
    }
    check(
        "{x1 data-x=1}\n+ ^[a\\][\\]\\]`]`[^][]\\][b](u)[^][]\\ \r\n",
        "{x1 data-x=1}\n+ ^[a\\][\\]\\]`]`[^][]\\][b](u)[^][]\\\n",
    );
}

#[test]
fn an_emphasis_over_a_line_that_starts_with_its_mark_is_braced() {
    check(" /b\n\t\\/a/ and/or /b\n", "{/b\n/a/} and/or /b\n");
}
