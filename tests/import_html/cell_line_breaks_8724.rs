//! C2-M-038: a `<br>` in a cell without blocks is a hard break, which the writer spells with a continuation row
//! (carve#8724).

use carve::api::{self, ImportOptions};

const SPACE: &str = "import-whitespace-normalized";
const NODE: &str = "structure-unspellable";

#[test]
fn a_br_of_a_cell_starts_a_continuation_row() {
    for (cells, source, codes) in [
        (
            "<td>a<br>b<br>c</td><td>x<br>y</td>",
            "| a\\ | x\\ |\n+ b\\ | y |\n+ c | |\n",
            vec![],
        ),
        ("<th>a<br>b</th>", "|= a\\ |\n+ b |\n", vec![]),
        ("<td>a<br><br>b</td>", "| a\\ |\n+ \\ |\n+ b |\n", vec![]),
        (
            "<td><b>a</b><br><i>b</i></td>",
            "| *a*\\ |\n+ /b/ |\n",
            vec![],
        ),
        ("<td><b>a<br>b</b></td>", "| *a*\\ |\n+ *b* |\n", vec![NODE]),
        ("<td>a<br>\nb</td>", "| a\\ |\n+ b |\n", vec![SPACE]),
        ("<td>a\n<br>b</td>", "| a\\ |\n+ b |\n", vec![SPACE]),
        ("<td>a\nb</td>", "| a b |\n", vec![SPACE]),
        ("<td>a\nb<br>c</td>", "| a b\\ |\n+ c |\n", vec![SPACE]),
        ("<td><br>a</td>", "| a |\n", vec![SPACE]),
        ("<td>a<br></td>", "| a |\n", vec![SPACE]),
        ("<td><br></td>", "| |\n", vec![SPACE]),
        ("<td><p>a<br>b</p></td>", "| a b |\n", vec![NODE]),
    ] {
        let html = format!("<table><tr>{cells}</tr></table>");
        let result = api::import_document(&html, &ImportOptions::default()).unwrap();
        let found: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| entry.code.to_string())
            .collect();
        assert_eq!(
            (result.source.as_str(), found),
            (source, codes.iter().map(ToString::to_string).collect()),
            "{cells}"
        );
    }
}
