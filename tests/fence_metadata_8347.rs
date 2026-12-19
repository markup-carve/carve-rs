use carve::api::{Carve, FormatOptions};

#[test]
fn held_blanks_separate_metadata_after_an_item_fence() {
    let host = Carve::new();
    for (input, expected) in [
        ("- ```\n\n---l", "- ```\n  ```\n\n---l\n---\n"),
        ("- ```\n---l", "- ```\n  ```\n---l\n"),
        ("- %%%\n\n---l", "- %%%\n  %%%\n\n---l\n---\n"),
    ] {
        for source in [input, expected] {
            assert_eq!(
                host.format(source, &FormatOptions::default())
                    .expect("format"),
                expected
            );
        }
    }
}
