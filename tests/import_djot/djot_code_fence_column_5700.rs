//! carve-rs#5700: djot.js 0.3.2 keeps a code line from the fence's column on the source line,
//! also where a shifted quote marker leaves the line right of the nested item's content.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn far_right_quote_marker_keeps_the_space_before_the_code() {
    for task in ["- [ ]", "* [x]"] {
        let mark = if task == "- [ ]" { " " } else { "x" };
        assert_eq!(
            source(&format!("{task} > - ```\n         > j\nend\n")),
            format!("- [{mark}] > - ```\n  >    j\n  >   ```\n\nend\n"),
        );
    }
}

#[test]
fn quote_marker_at_the_fence_column_is_code() {
    assert_eq!(
        source("- [ ] > - ```\n          > j\nend\n"),
        "- [ ] > - ```\n  >   > j\n  >   ```\n\nend\n"
    );
}

#[test]
fn fence_column_counts_a_note_label_in_utf16_units() {
    assert_eq!(
        source("[^é]: ```\n         x\n         ```\n\nt[^é]\n"),
        "[^é]: ```\n         x\n      ```\n\nt[^é]\n"
    );
}
