//! GFM references from the 0.1 assertions in
//! `a_markdown_reference_definition_does_not_loosen_its_list.rs` and
//! JavaScript `a-reference-definition-in-a-footnote-body-is-the-documents.test.ts`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn used_reference_keeps_its_form_and_definition() {
    assert_eq!(
        imported("[x][r]\n\n[r]: https://e\n"),
        "[x][r]\n\n[r]: https://e\n"
    );
    assert_eq!(imported("[w][r]\n\n[r]: <>\n"), "[w][r]\n\n[r]:\n");
}

#[test]
fn definition_continuation_title_and_literal_backslash_survive() {
    assert_eq!(
        imported("[x][r]\n\n[r]: /u\n  \"title\"\n"),
        "[x][r]\n\n[r]: /u \"title\"\n"
    );
    assert_eq!(
        imported("[x][r]\n\n[r]: /u\n\"title\"\n"),
        "[x][r]\n\n[r]: /u \"title\"\n"
    );
    assert_eq!(
        imported("[x][r]\n\n[r]: foo\\bar\n"),
        "[x][r]\n\n[r]: foo\\bar\n"
    );
}

#[test]
fn unused_definition_survives() {
    assert_eq!(imported("[a]: /u\n---\n"), "***\n\n[a]: /u\n");
}

#[test]
fn a_paragraph_line_is_not_an_unused_definition() {
    let output = imported("text\n[a]: /u\n");
    assert!(!output.contains("\n\n[a]: /u"), "{output:?}");
    let quoted = imported("> text\n> [a]: /u\n");
    assert!(!quoted.contains("\n\n[a]: /u"), "{quoted:?}");
    let note = imported("text\n[^a]: note\n");
    assert_eq!(note, "text\n\n[^a]: note\n");
    let code = imported("[x]: /u\n\n`[fake]: /bad`\n");
    assert_eq!(code, "`[fake]: /bad`\n\n[x]: /u\n");
}

#[test]
fn list_item_definition_keeps_its_key() {
    let output = imported("- [r]: /u\n\n[x][r]\n");
    assert_eq!(output, "- %%\n\n[x][r]\n\n[r]: /u\n");
}

#[test]
fn autolink_keeps_authored_destination() {
    assert_eq!(imported("<https://e.com/a[b]>\n"), "<https://e.com/a[b]>\n");
    assert_eq!(imported("<https://e.com/ü>\n"), "<https://e.com/ü>\n");
}

#[test]
fn footnote_reference_keeps_form() {
    assert_eq!(
        imported("a[^1]\n\n[^1]: [x][r]\n\n    [r]: <https://e>\n"),
        "a[^1]\n\n[^1]: [x][r]\n\n[r]: https://e\n"
    );
}

#[test]
fn alert_shaped_reference_remains_a_link() {
    assert_eq!(
        imported("[!NOTE]: /u\n\n>\n> [!NOTE]\n> x\n"),
        "> [!NOTE][]\n> x\n\n[!NOTE]: /u\n"
    );
}

#[test]
fn unused_footnote_definition_survives() {
    assert_eq!(
        imported("[^a]:\n    > \\[!NOTE]\n    > x\n"),
        "[^a]: > [!NOTE]\n  > x\n"
    );
}

#[test]
fn reference_family_1000_variants() {
    for i in 0..1000 {
        let label = format!("item{i}");
        let key = format!("ref{i}");
        let body = format!("[{label}][{key}]");
        let wrapped = match i % 4 {
            0 => body.clone(),
            1 => format!("> {body}"),
            2 => format!("- {body}"),
            _ => format!("before\n\n{body}"),
        };
        let input = format!("{wrapped}\n\n[{key}]: https://e.test/{i}\n");
        let output = imported(&input);
        assert!(output.contains(&body), "{input:?}: {output:?}");
        assert!(
            output.contains(&format!("[{key}]: https://e.test/{i}")),
            "{input:?}: {output:?}"
        );
    }
}

#[test]
fn heading_fragment_fixup_preserves_reference_form() {
    let output = imported("# Install Steps\n\n[steps][go]\n\n[go]: #install-steps\n");
    assert_eq!(
        output,
        "= Install Steps\n\n[steps][go]\n\n[go]: #Install-Steps\n"
    );
}
