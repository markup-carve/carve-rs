//! CC-2842, CC-2843 (carve#7433): an escaped backtick before a code span with a pipe in a header cell.

use carve::api::{Carve, FormatOptions};

#[test]
fn a_header_cell_keeps_the_escape() {
    for source in [
        "|= \\``a|b` |\n",
        "|= \\``a|b` |\n| x |\n",
        "|= c |= \\``a|b` |\n| x | y |\n",
        "|= \\``a|b` |= d |\n| x | y |\n",
        "|= c |\n|= \\``a|b` |\n| x |\n",
        "|= \\``a|b` |\n| \\``a|b` |\n",
        "|={>} \\``a|b` |\n",
        "> |= \\``a|b` |\n> | x |\n",
        "- |= \\``a|b` |\n  | x |\n",
    ] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .unwrap();
        assert_eq!(result.source, source);
        assert!(result.diagnostics.is_empty(), "{source:?}");
    }
}
