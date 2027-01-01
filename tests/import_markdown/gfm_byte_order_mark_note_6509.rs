//! carve-rs#6509, carve#9015: a Markdown file reads the same with a byte-order mark, and its ranges count the mark.

use carve::api::{Carve, ImportFormat, ImportOptions};

/// The message and range of a loss.
type Loss = (String, Option<(usize, usize)>);

fn import(input: &str, from: ImportFormat) -> (String, Vec<Loss>) {
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(from))
        .expect("import");
    let entries = imported
        .diagnostics
        .iter()
        .map(|entry| {
            let range = entry.range.as_ref();
            let span = range.map(|range| (range.start_offset, range.end_offset));
            (entry.message.clone(), span)
        })
        .collect();
    (imported.source, entries)
}

#[test]
fn a_file_reads_the_same_with_a_byte_order_mark() {
    for input in [
        "[^n]: k\n\nx\n",
        "[^n]: k\n",
        "> [^n]: k\n",
        "[^n]: k\n\n    | a |\n    |---|\n    | 1 |\n",
        "x[^n]\n\n[^n]: k\n",
        "[r]: /u\n\n[a][r]\n",
        "- [x] done\n",
        "> [!NOTE]\n> b\n",
        "```js title\nx\n```\n",
        "---\ntitle: x\n---\n\ntext\n",
        "| a |\n|---|\n| 1 | 2 |\n",
    ] {
        for from in [ImportFormat::Gfm, ImportFormat::Markdown] {
            let (source, mut entries) = import(input, from);
            for (_, range) in &mut entries {
                *range = range.map(|(start, end)| (start + 3, end + 3));
            }
            let marked = import(&format!("\u{feff}{input}"), from);
            assert_eq!(marked, (source, entries), "{input:?}");
        }
    }
    let (source, _) = import("[^n]: k\n\nx\n", ImportFormat::Gfm);
    assert_eq!(source, "x\n\n[^n]: k\n");
}

#[test]
fn a_second_mark_is_text() {
    let (source, _) = import("\u{feff}\u{feff}# h\n", ImportFormat::Gfm);
    // The writer keeps the text from reading as the mark of the Carve file.
    assert_eq!(source, "\n\u{feff}# h\n");
}
