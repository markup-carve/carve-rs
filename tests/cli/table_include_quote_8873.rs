//! C2-N-045, C2-N-063: an unclosed quote of a table include is reported at the quote in its file.
use std::process::Command;

#[test]
fn an_unclosed_quote_of_a_table_include_is_reported_at_the_quote() {
    let dir = std::env::temp_dir().join(format!("carve-8873-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (text, option, place) in [
        ("a,b\nc,d\"e\nf,\"g\n", "", "3:3"),
        ("a,b\nc,d\"e\nf,\"g\n", " @lines:1-2", "3:3"),
        ("a,b\nc,d\"e\nf,\"g\n", " @rows:2-2", "3:3"),
        ("a,b\nc,\"d\ne,f\n", "", "2:3"),
        ("# #region r\na,b\n# #endregion\nc,\"d\n", "", "4:3"),
        ("\u{feff}\"a,b\r\nc,d\r\n", "", "1:1"),
        ("a,b\r\n\u{e9}\u{e9},\"d\r\n", "", "2:4"),
        ("a,b\n\"", "", "2:1"),
    ] {
        std::fs::write(dir.join("bad.csv"), text).unwrap();
        let main = format!("{{table}}\n{{{{ bad.csv @code:csv{option} }}}}\n");
        std::fs::write(dir.join("main.crv"), main).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .current_dir(&dir)
            .args(["lint", "--include-root", ".", "--includes", "main.crv"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{text:?}{option}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            stdout.lines().next().unwrap(),
            format!(
                "bad.csv:{place}: error delimited-table-malformed This marked CSV/TSV fence has \
                 malformed quoting. It stays a table, and the cell with the unclosed quote holds \
                 the rest of the fence body. (included from main.crv:1:1)"
            ),
            "{text:?}{option}"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .current_dir(&dir)
            .args(["diagnostics", "--include-root", ".", "--includes", "--json"])
            .arg("main.crv")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        // The path names the table, also where the selection leaves the quote out.
        assert_eq!(
            report["files"][0]["diagnostics"][0]["path"], "/children/0/children/0",
            "{text:?}{option}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
