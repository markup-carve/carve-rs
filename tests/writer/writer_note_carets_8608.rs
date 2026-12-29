//! Backslashes beside a text note, a lost line end, a flattened mark and a lazy or joined line.

use serde_json::{Value, json};

type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The written source and the `code path` of each diagnostic of one JSON API call.
fn written(request: &Value) -> Checked<(String, Vec<String>)> {
    let reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let ok = reply.get("ok").ok_or_else(|| reply.to_string())?;
    let source = ok.get("source").or_else(|| ok.get("output"));
    let source = source.and_then(Value::as_str).ok_or("no source")?;
    Ok((source.to_owned(), diagnostics(ok)))
}

fn diagnostics(ok: &Value) -> Vec<String> {
    let list = ok.get("diagnostics").and_then(Value::as_array);
    let entry = |d: &Value| {
        let field = |name| d.get(name).and_then(Value::as_str).unwrap_or_default();
        format!("{} {}", field("code"), field("path"))
    };
    list.map(|list| list.iter().map(entry).collect())
        .unwrap_or_default()
}

fn format(source: &str) -> Checked<(String, Vec<String>)> {
    written(&json!({"call": "formatWithDiagnostics", "source": source}))
}

/// The tree of `source`, written without its source.
fn rewritten(source: &str) -> Checked<(String, Vec<String>)> {
    let parsed = carve::api::json::call(&json!({"call": "parse", "source": source}).to_string());
    let parsed: Value = serde_json::from_str(&parsed)?;
    let tree = parsed.pointer("/ok/tree").ok_or("no tree")?;
    written(&json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}}))
}

fn imported(html: &str) -> Checked<(String, Vec<String>)> {
    written(&json!({"call": "importDocument", "from": "html", "source": html}))
}

fn strong(children: &Value) -> Checked<String> {
    let children = json!([{"type": "strong", "children": children}]);
    let tree = json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [{"type": "paragraph", "children": children}],
    });
    Ok(written(&json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}}))?.0)
}

fn clean(source: &str) -> (String, Vec<String>) {
    (source.to_owned(), Vec::new())
}

const VALUE: &str = "field-unspellable";
const NODE: &str = "structure-unspellable";

/// carve#8608: one caret that needs its backslash keeps none on the other pairs of the paragraph.
#[test]
fn a_caret_pair_loses_its_backslash_apart_from_the_others() -> Checked {
    for (source, expected) in [
        (
            "^[a [\\^[b]](u) [\\^[b]](u) z",
            "^[a [^[b]](u) [\\^[b]](u) z\n",
        ),
        (
            "^[a [\\^b](u) [\\^[b]](/u) [\\^c](t)",
            "^[a [^b](u) [^[b]](/u) [\\^c](t)\n",
        ),
        (
            "- [x\\]y](u)\n- ^[a [\\^[b]](/u) \\*t*",
            "- [x\\]y](u)\n- ^[a [^[b]](/u) \\*t*\n",
        ),
    ] {
        assert_eq!(format(source)?, clean(expected));
    }
    Ok(())
}

/// carve#8648: a text note before a caret pair needs no backslash once its closers have theirs.
#[test]
fn a_text_note_before_a_caret_pair_stays_bare() -> Checked {
    assert_eq!(
        rewritten("^[[^[^[]][]^[\\][\\^a](u)\\^[a]")?,
        clean("^[[^[^[]][]^[\\][\\^a](u)^\\[a\\]\n")
    );
    Ok(())
}

/// carve#8554, first two shapes: the space before a CR ends the line as text, so the repairs behind it go on.
#[test]
fn a_lost_space_at_the_line_end_keeps_no_repair_from_the_line() -> Checked {
    let lost = |node: usize| {
        vec![
            format!("{NODE} /children/0/children/{node}"),
            format!("{VALUE} /children/0/children/{}/value", node + 1),
        ]
    };
    assert_eq!(
        format("^\\[a] [^]\\ \r")?,
        ("^\\[a] \\[^]\u{a0}\n".to_owned(), lost(1))
    );
    assert_eq!(
        format("^[a\\][\\]\\]`]`[^][]\\][b](u)[^][]\\ \r")?,
        (
            "^[a\\][\\]\\]`]`[^][]\\][b](u)[^][]\u{a0}\n".to_owned(),
            lost(6)
        )
    );
    Ok(())
}

/// carve#8554, third shape: a hard break behind the caret is a footnote key, a bare line ending is none.
#[test]
fn a_caret_label_with_a_hard_break_forms_in_no_pending_note() -> Checked {
    let label = "^\\[a][\\^\\\n](u)\n";
    assert_eq!(format("^[a\\][\\^\\\n](u)")?, clean(label));
    assert_eq!(rewritten("^[a\\][\\^\\\n](u)")?, clean(label));
    let verse = "::: \\\n^[a\\][^\n](u)\n:::\n";
    assert_eq!(format(verse)?, clean(verse));
    Ok(())
}

/// carve-rs#6179: a `%%` in one caret label leaves the scan of the text notes alone.
#[test]
fn a_percent_pair_in_a_caret_label_keeps_the_notes_bare() -> Checked {
    for (html, expected) in [
        (
            r#"<p><a href="u">^%%</a> ^[a]<a href="u">^</a>]</p>"#,
            "[\\^%%](u) ^[a\\][^](u)\\]\n",
        ),
        (
            r#"<p>^[a]<a href="u">^[x]%%</a>]</p>"#,
            "^[a\\][^[x]%%](u)\\]\n",
        ),
    ] {
        assert_eq!(imported(html)?.0, expected);
    }
    Ok(())
}

/// carve-rs#6196: the two forms the sweep of that ticket left open.
#[test]
fn a_span_and_a_note_before_a_caret_label_take_the_shorter_form() -> Checked {
    let source = "^[[\\^]{.c}{.c}[^][]{[{}";
    let expected = "^[[\\^]{.c .c}[^][]{[{}\n";
    assert_eq!(format(source)?, clean(expected));
    assert_eq!(rewritten(source)?, clean(expected));
    Ok(())
}

/// carve#8909: a caret span behind an open bracket of an earlier text joins its attribute blocks too.
#[test]
fn a_caret_span_behind_an_open_bracket_joins_its_attribute_blocks() -> Checked {
    for (source, expected) in [
        (
            ".c}{.c}[^][]{[{}\n^[[\\^]{.c}{.c}[^][]{[{}",
            ".c}{.c}[^][]{[{}\n^[[\\^]{.c .c}[^][]{[{}\n",
        ),
        ("[ ^[[\\^]{.c}{.d}[^][]", "[ ^[[\\^]{.c .d}[^][]\n"),
        ("[ ^[[\\^]{.c}{.d} [^][]", "[ ^[[\\^]{.c .d} [^][]\n"),
        ("[ ^[[\\^](u){.c}{.d}[^][]", "[ ^[[\\^](u){.c .d}[^][]\n"),
        ("^[[\\^]{.c}{.d} [^][]", "^[[\\^]{.c .d} [^][]\n"),
        (
            "{[{}]\\[^[[\\^]{.c}{.d}[^][]{.c}",
            "{[{}]\\[^[[\\^]{.c .d}[^][]{.c}\n",
        ),
    ] {
        assert_eq!(format(source)?, clean(expected));
        assert_eq!(format(expected)?, clean(expected));
        assert_eq!(rewritten(source)?, clean(expected));
    }
    // The other blocks of the group keep their spelling.
    let source = "- ^[a [^][x]\n- ^[[\\^]{.c}{.d} [^][]";
    let expected = "- ^[a [^][x]\n- ^[[\\^]{.c .d} [^][]\n";
    assert_eq!(format(source)?, clean(expected));
    assert_eq!(format(expected)?, clean(expected));
    Ok(())
}

/// The caret spans of authored blocks are found in the tree, whichever item holds them.
#[test]
fn caret_spans_join_their_attribute_blocks_in_every_item() -> Checked {
    for (source, expected) in [
        (
            "- ^[[\\^]{.c}{.d} [^][]\n- ^[[\\^]{.c}{.d} [^][]",
            "- ^[[\\^]{.c .d} [^][]\n- ^[[\\^]{.c .d} [^][]\n",
        ),
        (
            "- ^[[\\^]{.c}{.d} [^][]\n- plain",
            "- ^[[\\^]{.c .d} [^][]\n- plain\n",
        ),
        (
            "- plain\n- ^[[\\^]{.c}{.d} [^][]",
            "- plain\n- ^[[\\^]{.c .d} [^][]\n",
        ),
    ] {
        assert_eq!(format(source)?, clean(expected));
        assert_eq!(format(expected)?, clean(expected));
    }
    Ok(())
}

/// A list with more items than the authored blocks have trials is written from the tree.
#[test]
fn caret_spans_join_their_attribute_blocks_in_a_long_list() -> Checked {
    for items in [32, 33, 70] {
        let source = "- a ^[[\\^]{.c}{.d} [^][]\n".repeat(items);
        let expected = "- a ^[[\\^]{.c .d} [^][]\n".repeat(items);
        assert_eq!(format(&source)?, clean(&expected));
        assert_eq!(format(&expected)?, clean(&expected));
    }
    Ok(())
}

/// The caret of another pair in the note stays bare beside the escaped one, and the next format keeps it.
#[test]
fn another_caret_pair_stays_bare_beside_an_escaped_lone_caret() -> Checked {
    let expected = "^[a [^][x]^[]{.c .d} ^[[\\^][x][^][]\n";
    let source = "^[a [^][x]^[]{.c}{.d} ^[[\\^][x][^][]";
    assert_eq!(format(source)?, clean(expected));
    assert_eq!(format(expected)?, clean(expected));
    Ok(())
}

/// A caret pair behind the joined blocks keeps the backslash of its author, and a caret span inside a mark its source.
#[test]
fn joined_attribute_blocks_leave_the_spelling_beside_them() -> Checked {
    for (source, expected) in [
        (
            "^[[\\^]{.c}{.d}^[\\^][x] [^][]",
            "^[[\\^]{.c .d}^[\\^][x] [^][]\n",
        ),
        (
            "^[[\\^](u){.c}{.d}\\^[\\^][x] [^][]",
            "^[[\\^](u){.c .d}^[\\^][x] [^][]\n",
        ),
        ("*^[[\\^]{.c}{.d}*\\] [^][]", "*^[[\\^]{.c}{.d}*\\] [^][]\n"),
        ("*^[[\\^]{.c}{.d}* [^][]", "*^[[\\^]{.c}{.d}* [^][]\n"),
    ] {
        assert_eq!(format(source)?, clean(expected));
        assert_eq!(format(expected)?, clean(expected));
    }
    // Without a source, the lone carets have their turn before the other pairs.
    let written = rewritten("- ^[[\\^]{.d}*[^][]\n- ^[[\\^]{.c}[^]()[\\^]{.d}^[[\\^][x]")?;
    assert_eq!(format(&written.0)?, written);
    Ok(())
}

/// Without a source, a group of several leaf blocks is written in a form that the next format keeps.
#[test]
fn a_caret_span_in_another_item_is_stable_without_a_source() -> Checked {
    let written = rewritten("- [[^][x]\n- ^[[\\^]{.d}[^][]")?;
    assert_eq!(written, clean("- [\\[^][x]\n- ^[[\\^]{.d}[^][]\n"));
    assert_eq!(format(&written.0)?, written);
    Ok(())
}

/// C2-W-088: a source that differs only in its escapes keeps those of its author, so the next format is the same.
#[test]
fn a_caret_span_before_another_note_is_stable() -> Checked {
    for source in [
        "^[[\\^]{.c}{.d}a[^][]^[[\\^]{.c}",
        "^[[\\^]{.c}[^][]{[{}[\\^]{.c}{.d}",
        "^[[\\^]{.c}{.d}`k`^[[\\^]{.c}[^][]]",
        "![a](b)\n^ [ ^[[\\^]{.c}{.d}^[[\\^]{.c}{.d}[^][]",
        "> ^[[\\^]{.c}{.d}^[[^][]]\n>\n> [ ^[[\\^](u)[^][]",
        ". [[^]{}\n. ^[[\\^]{}[^b]{}\n[^][]",
        "|^[[\\^]{}[^][]|^[\\][x][]\\][^][x]|",
        ". ^[[\\^]{.c}{.d}\\]\\]{[{}[^][x]^[[\\^]{.c}{.d}\n. ^[[\\^]{.c}{.d}[^][]\n[[^b]{}*b*",
    ] {
        let written = format(source)?;
        assert_eq!(format(&written.0)?, written);
        assert_eq!(written.1, Vec::<String>::new());
    }
    Ok(())
}

/// carve#8605: a link that opens one bracket late reports the bracket kind for the whole paragraph.
#[test]
fn an_empty_link_that_opens_late_escapes_every_bracket() -> Checked {
    for (source, expected) in [
        ("[z] ^[[\\[]()", "\\[z] ^\\[[\\[]()\n"),
        ("^[[\\[]() [r]", "^\\[[\\[]() \\[r]\n"),
        ("a [ b ^[[\\[x](/u)", "a \\[ b ^\\[[\\[x](/u)\n"),
    ] {
        assert_eq!(rewritten(source)?, clean(expected));
    }
    Ok(())
}

/// carve-rs#6160: a caret that only read on because of a later opener, and the lazy line behind a braced comment.
#[test]
fn a_caret_and_a_lazy_line_beside_another_repair() -> Checked {
    let html = "<p><strong>[a]: x</strong> ^<em>^[</em>[a](u)</p>";
    assert_eq!(
        imported(html)?.0,
        "*\\[a\\]\\: x* \\^/\\^\\[/\\[a\\]\\(u\\)\n"
    );
    let lazy = format("[^a]: *a \\----> {% b\n  c %}\n{*\n- (*\n\n  - +\nx\n")?;
    assert!(lazy.0.ends_with("\n\n  - x\n"), "{lazy:?}");
    Ok(())
}

/// carve-rs#6183: a CR at the end of the group is the one loss, and the block keeps its authored bytes.
#[test]
fn a_lost_cr_leaves_the_authored_block_alone() -> Checked {
    let lost = |node: usize| vec![format!("{VALUE} /children/0/children/{node}/value")];
    for source in ["<u> <-\\---\r", "= \\<-\\---\r"] {
        assert_eq!(format(source)?, (format!("{source}\n"), lost(2)));
    }
    assert_eq!(
        format("\r\r\n\"\\a\\---->")?,
        ("\r\n\"\\a\\---->\n".to_owned(), lost(0))
    );
    Ok(())
}

/// carve-rs#6157: a joined row is the leaf of all its lines, so the lint mark on its second line counts.
#[test]
fn a_tag_on_a_joined_row_line_is_escaped_and_reported() -> Checked {
    let source = "|x|\n+<x>|";
    assert_eq!(format(source)?, clean("| x |\n+ \\<x> |\n"));
    let reply = carve::api::json::call(&json!({"call": "lint", "source": source}).to_string());
    let reply: Value = serde_json::from_str(&reply)?;
    let ok = reply.get("ok").ok_or("no result")?;
    assert_eq!(
        diagnostics(ok),
        ["bare-html-tag /children/0/children/0/children/0"]
    );
    // A comment line between the lines of a row is no line of it.
    let source = "|x|\n%% <x>\n+y|\n";
    let reply = carve::api::json::call(&json!({"call": "lint", "source": source}).to_string());
    let reply: Value = serde_json::from_str(&reply)?;
    assert_eq!(
        diagnostics(reply.get("ok").ok_or("no result")?),
        ["comment-splits-table-row /children/0/children/0/children/0"]
    );
    Ok(())
}

/// carve#8524: a mark and a brace that meet only once the pieces are joined.
#[test]
fn a_mark_and_a_brace_of_a_joined_construct_close_no_pair() -> Checked {
    let cite = |raw: &str| json!({"type": "citation_group", "raw": raw, "children": []});
    let none = json!({"type": "emphasis", "children": []});
    assert_eq!(
        strong(&json!([cite("x* y \\"), cite("*"), none, cite("} z")]))?,
        "{*x* y \\*} z*}\n"
    );
    assert_eq!(
        strong(&json!([cite("x* y `a*"), none, cite("}b` z")]))?,
        "{*x* y `a*}b` z*}\n"
    );
    Ok(())
}

/// carve-rs#6144: the braced pair keeps a mark before a suffix that the text cannot hold.
#[test]
fn a_mark_run_behind_a_brace_stays_in_its_pair() -> Checked {
    let text = json!({"type": "text", "value": "***", "lang": "fr"});
    assert_eq!(
        strong(&json!([{"type": "text", "value": "x{"}, text]))?,
        "{*x\\{****}\n"
    );
    Ok(())
}

/// The caret pairs, line ends and lazy lines beside the rows above, each right before those were.
#[test]
fn the_neighbors_of_the_repaired_shapes_keep_their_nodes() -> Checked {
    // A CR in front of a closing mark is no line end.
    let source = "^[\\][^][][]^[\\]*x\r*\n";
    let expected = "^[\\][^][]\\[\\]^\\[\\]*x\r*\n";
    assert_eq!(format(source)?, clean(expected));
    // A footnote key label beside labels that a pending note lets form.
    for key in ["^%%", "^ab"] {
        let source = std::format!("^[\\][{key}]()[^\\]][]\\][^][]");
        let expected = std::format!("^[\\][\\{key}]()[^\\]][]\\][^][]\n");
        assert_eq!(rewritten(&source)?, clean(&expected));
    }
    // The key of a collapsed reference behind an arrow run.
    let source = "^[\\][^][]\\---->\n";
    assert_eq!(rewritten(source)?, clean(source));
    assert_eq!(
        format(&std::format!("\r\r\n{source}"))?.0,
        std::format!("\r\n{source}")
    );
    // The tag takes its backslash on the first pass, also behind a lost line end.
    let (written, lost) = format("- <u>\\ \r\r\n- \\---->\n")?;
    assert_eq!(written, "- \\<u>\u{a0}\n- \\---->\n");
    assert_eq!(lost.len(), 2);
    Ok(())
}

/// C2-W-091: an imported note keeps its escapes on the next format.
#[test]
fn an_imported_note_before_a_caret_link_is_stable() -> Checked {
    for html in [
        r#"<p>^[a] [x ^[[b]<a href="u">^</a> [z]</p>"#,
        r#"<p>^[a] [x] [y b]<a href="u">^</a></p>"#,
        r#"<p>^[a] [ [ ^[b]<a href="u">^</a>]</p>"#,
    ] {
        let written = imported(html)?.0;
        assert_eq!(format(&written)?, clean(&written));
    }
    Ok(())
}

/// C2-I-033: the scan of a caret label for quoted brackets takes one pass over a run of open blocks.
#[test]
fn a_run_of_open_blocks_in_a_caret_label_is_scanned_once() -> Checked {
    let source = std::format!("^[a [\\^{}\\]](u)", "{k=".repeat(20_000));
    assert_eq!(format(&source)?.1, Vec::<String>::new());
    Ok(())
}
