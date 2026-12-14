use carve::api::{Carve, ImportFormat, ImportOptions, WriteOptions};

fn imported(input: &str) -> String {
    let carve = Carve::new();
    let imported = carve
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("imported tree writes")
        .source
}

#[test]
fn terminal_blank_in_unclosed_container_fence() {
    for (input, expected) in [
        ("- ```\n  x\n  \n", "- ```\n  x\n  ```\n"),
        ("> ```\n> x\n> \n", "> ```\n> x\n> ```\n"),
    ] {
        assert_eq!(imported(input), expected, "{input:?}");
    }
}

#[test]
fn terminal_blank_variants_match_container_contract() {
    let mut checked = 0;
    for (prefix, body) in [("- ", "  "), ("> ", "> ")] {
        for line_ending in ["\n", "\r\n"] {
            for payload_lines in 1..=100 {
                for blanks in 1..=5 {
                    let mut input = format!("{prefix}```{line_ending}");
                    for _ in 0..payload_lines {
                        input.push_str(body);
                        input.push('x');
                        input.push_str(line_ending);
                    }
                    for _ in 0..blanks {
                        input.push_str(body);
                        input.push_str(line_ending);
                    }
                    let mut expected = format!("{prefix}```\n");
                    for _ in 0..payload_lines {
                        expected.push_str(body);
                        expected.push_str("x\n");
                    }
                    for _ in 1..blanks {
                        expected.push_str(if prefix == "> " { ">\n" } else { "\n" });
                    }
                    expected.push_str(body);
                    expected.push_str("```\n");
                    assert_eq!(imported(&input), expected, "{input:?}");
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 2_000);
}

#[test]
fn earlier_container_fence_does_not_change_final_top_level_fence() {
    let input = "- ```\n  a\n  ```\n\n```\nx\n \n";
    let actual = imported(input);
    assert!(actual.contains("```\nx\n \n```"), "{actual:?}");
}
