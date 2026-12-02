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
    // carve-rs#5202: `[r]:` is text in 0.2 (C2-B-083, C2-W-056), so the reference is written inline.
    assert_eq!(imported("[w][r]\n\n[r]: <>\n"), "[w]()\n");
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
fn multiline_label_and_destination_survive() {
    assert_eq!(
        imported("[x][foo bar]\n\n[foo\nbar]: /u\n"),
        "[x][foo bar]\n\n[foo bar]: /u\n"
    );
    assert_eq!(imported("[x][r]\n\n[r]:\n /url\n"), "[x][r]\n\n[r]: /url\n");
    assert_eq!(
        imported("[x][r]\n\n[r]:\n\"t\"\n"),
        "[x][r]\n\n[r]: \"t\"\n"
    );
}

#[test]
fn multiline_definition_family_500_variants() {
    for i in 0..500 {
        let key = format!("ref{i}");
        let (input, expected) = match i % 4 {
            0 => (
                format!("[x][ref {i}]\n\n[ref\n{i}]: /u{i}\n"),
                format!("[x][ref {i}]\n\n[ref {i}]: /u{i}\n"),
            ),
            1 => (
                format!("[x][{key}]\n\n[{key}]:\n /u{i}\n"),
                format!("[x][{key}]\n\n[{key}]: /u{i}\n"),
            ),
            2 => (
                format!("[x][{key}]\n\n[{key}]: /u{i}\n  \"tip{i}\"\n"),
                format!("[x][{key}]\n\n[{key}]: /u{i} \"tip{i}\"\n"),
            ),
            _ => (
                format!("- [{key}]: /u{i}\n\n[x][{key}]\n"),
                format!("- %%\n\n[x][{key}]\n\n[{key}]: /u{i}\n"),
            ),
        };
        assert_eq!(imported(&input), expected, "{input:?}");
    }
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

#[test]
fn escaped_and_entity_labels_keep_a_spellable_key() {
    assert_eq!(
        imported("[x\\]y]: /u\n\n[x\\]y][]\n"),
        "[x\\]y][]\n\n[x\\]y]: /u\n"
    );
    assert_eq!(
        imported("[a\\*b]: /u\n\n[x][a\\*b]\n"),
        "[x][a*b]\n\n[a*b]: /u\n"
    );
    assert_eq!(
        imported("[a&#93;b]: /u\n\n[a&#93;b]\n"),
        "[a\\]b]\n\n[a\\]b]: /u\n"
    );
    assert_eq!(
        imported("[a&ouml;]: /u&amp;v \"t&amp;s\"\n\n[x][a&ouml;]\n"),
        "[x][aö]\n\n[aö]: /u&v \"t&s\"\n"
    );
}

#[test]
fn indented_destination_on_the_next_line_survives() {
    assert_eq!(
        imported("[r][]\n\n[r]:\n   /a&amp;b\n"),
        "[r][]\n\n[r]: /a&b\n"
    );
}

#[test]
fn multiline_link_text_keeps_its_reference() {
    assert_eq!(imported("[a\nb][r]\n\n[r]: /x\n"), "[a\nb][r]\n\n[r]: /x\n");
}

#[test]
fn unused_note_resolves_document_definitions() {
    assert_eq!(
        imported("[^n]: [link][r]\n\n[r]: /u\n"),
        "[^n]: [link][r]\n\n[r]: /u\n"
    );
    assert_eq!(
        imported("[^a]: one\n[^b]: [l][r] and [^a]\n\n[r]: /u\n"),
        "[^a]: one\n\n[^b]: [l][r] and [^a]\n\n[r]: /u\n"
    );
}

#[test]
fn denied_definition_is_dropped() {
    assert_eq!(imported("[r]: javascript:x\n"), "\n");
    assert_eq!(
        imported("[^n]: [link][r]\n\n[r]: javascript:x\n"),
        "[^n]: \\[link]\\[r]\n"
    );
}

#[test]
fn destination_with_a_space_stays_an_inline_link() {
    assert_eq!(imported("[r]: <a b>\n\n[r][]\n"), "[r][]\n\n[r]: a%20b\n");
    assert_eq!(
        imported("[x][r]\n\n[r]:\n<a b> \"t\"\n"),
        "[x][r]\n\n[r]: a%20b \"t\"\n"
    );
}

#[test]
fn definition_scan_follows_commonmark_definition_syntax() {
    assert_eq!(imported("`\n[r]: /u\n`\n"), "`[r]: /u`\n");
    assert_eq!(imported("- a `x\n- [r]: /u` b\n"), "- a `x\n- [r]: /u` b\n");
    assert_eq!(imported("[r]: /u (t) )\n"), "[r]: /u (t) )\n");
    assert_eq!(
        imported("- [r]: /u \"t\n- m\"\n"),
        "- [r]: /u \\\"t\n- m\\\"\n"
    );
    let multiline = Carve::new()
        .import_from(
            "[y][r]\n\n[r]: /u \"t\nm\"\n",
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    // C2-W-056: a definition title spans one line, so the reference stays inline,
    // as carve-js writes it (carve#7258).
    assert!(
        multiline
            .diagnostics
            .iter()
            .any(|entry| entry.code == "field-unspellable"
                && entry.path.as_deref() == Some("/children/0/children/0/tooltip")),
        "{:?}",
        multiline.diagnostics
    );
    assert!(
        !multiline
            .diagnostics
            .iter()
            .any(|entry| entry.code == "structure-unspellable"),
        "{:?}",
        multiline.diagnostics
    );
}

#[test]
fn unused_note_keeps_lazy_lines_no_block_start_interrupts() {
    assert_eq!(
        imported("a `x\n[^a]: note\n` b\n"),
        "a `x\n\n[^a]: note\n  ` b\n"
    );
    assert_eq!(imported("[^a]: note\n| t\n"), "[^a]: note\n  | t\n");
    assert_eq!(imported("[^a]: note\n#tag\n"), "[^a]: note\n  \\#tag\n");
    assert_eq!(imported("[^a]: note\n```x`\n"), "[^a]: note\n  ```x`\n");
}

#[test]
fn a_definition_shaped_line_inside_a_paragraph_stays_text() {
    assert_eq!(
        imported("[r]: /u\ntext\n[z]: /bad\n"),
        "text\n[z]: /bad\n\n[r]: /u\n"
    );
    assert_eq!(imported("- a\n[r]: /u\n"), "- a\n  [r]: /u\n");
    assert_eq!(
        imported("# h\n[r]: /u\n\n[y][r]\n"),
        "= h\n\n[y][r]\n\n[r]: /u\n"
    );
}

/// 0.1 `carve migrate --from markdown` lifts an unused note out of its
/// container with its continuation lines.
#[test]
fn unused_note_inside_a_container_is_kept() {
    assert_eq!(imported("> [^a]: note\n"), ">\n\n[^a]: note\n");
    assert_eq!(
        imported("> [^a]: note\n> more\n> > q\n"),
        "> > q\n\n[^a]: note\n  more\n"
    );
    assert_eq!(
        imported("- > [^a]: note\n  > more\n"),
        "- >\n\n[^a]: note\n  more\n"
    );
}
