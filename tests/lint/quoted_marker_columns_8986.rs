//! C2-B-003 to C2-B-005: the column of a marker behind a quote mark counts from that mark, also where the mark stands on
//! the line of a list marker (carve#8986).

use carve::api::{LintOptions, lint};

/// Code, line and column of each finding in ASCII text.
fn found(source: &str) -> Vec<(String, usize, usize)> {
    let report = lint(source, &LintOptions::default()).unwrap();
    report
        .diagnostics
        .iter()
        .map(|entry| {
            let before = &source[..entry.range.unwrap().start_offset];
            let line = before.rfind('\n').map_or(0, |at| at + 1);
            let number = before.matches('\n').count() + 1;
            (entry.code.to_string(), number, before.len() - line + 1)
        })
        .collect()
}

#[test]
fn aligned_markers_have_no_finding() {
    for source in [
        "- > - ok\n  > - ok2\n",
        "- > - a\n  > - b\n",
        "- > 1. a\n  > 2. b\n",
        "1. > - a\n   > - b\n",
        "- > > - a\n  > > - b\n",
        "- - > - a\n    > - b\n",
        "> - > - a\n>   > - b\n",
        "- >  - a\n  >  - b\n",
        "- [ ] > - a\n  > - b\n",
        "- > - é\n  >   - b\n  > - c\n",
    ] {
        assert_eq!(found(source), [], "{source:?}");
    }
}

#[test]
fn markers_out_of_line_keep_their_finding() {
    for (source, line, column) in [
        ("- >  - a\n  > - b\n", 2, 5),
        (">  - a\n> - b\n", 2, 3),
        ("- > >  - a\n  > > - b\n", 2, 7),
    ] {
        let code = "uneven-list-indent".to_string();
        assert_eq!(found(source), [(code, line, column)], "{source:?}");
    }
}
