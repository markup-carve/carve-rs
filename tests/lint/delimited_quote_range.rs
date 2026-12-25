//! C2-W-138: diagnostics point into the source, including container prefixes.
use carve::lint::{LintOptions, lint};

#[test]
fn unclosed_quote_is_located_in_the_original_line() {
    for newline in ["\n", "\r\n"] {
        for prefix in ["> ", "> > ", ""] {
            let input = ["{table}", "```csv", "a,b", "1,\"2", "```"]
                .map(|line| format!("{prefix}{line}{newline}"))
                .concat();
            let findings = lint(&input, &LintOptions::default());
            let found = findings
                .iter()
                .find(|f| f.code == "delimited-table-malformed")
                .and_then(|f| f.pos);
            assert_eq!(found.map(|p| p.start()), input.find('"'));
            assert_eq!(found.map(|p| p.end()), input.find('"').map(|at| at + 1));
        }
    }
}
