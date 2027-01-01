//! A wrapper without source delimiters exposes its content to a surrounding pair.

use crate::text_language::check_language;
use crate::tree_losses::beside_the_list;
use carve::api::{Carve, Error, RenderOptions, TreeReadOptions, WriteOptions, decode_tree};

fn check(nodes: &str, expected: &str, paths: &[&str]) -> Result<(), Error> {
    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}]}}"#
    );
    let tree = decode_tree(&source, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, expected);
    assert_eq!(
        result.diagnostics.len(),
        paths.len(),
        "{:?}",
        result.diagnostics
    );
    for (diagnostic, path) in result.diagnostics.iter().zip(paths) {
        assert_eq!(diagnostic.code, "structure-unspellable");
        assert_eq!(diagnostic.path.as_deref(), Some(*path));
    }
    Ok(())
}

#[test]
fn the_break_before_a_closing_star_needs_braces() -> Result<(), Error> {
    check(
        r#"{"type":"text","value":"a\\"},{"type":"strong","children":[{"type":"text","value":"c"},{"type":"small_caps","children":[{"type":"soft_break"}]}]}"#,
        "a\\\\{*c\n*}\n",
        &["/children/0/children/1/children/1"],
    )
}

#[test]
fn nesting_exposes_a_leading_space_to_emphasis() -> Result<(), Error> {
    check(
        r#"{"type":"emphasis","children":[{"type":"small_caps","children":[{"type":"small_caps","children":[{"type":"text","value":" word"}]}]}]}"#,
        "{/ word/}\n",
        &[
            "/children/0/children/0/children/0",
            "/children/0/children/0/children/0/children/0",
        ],
    )
}

#[test]
fn an_empty_text_inside_a_wrapper_emits_no_delimiter() -> Result<(), Error> {
    check(
        r#"{"type":"strong","children":[{"type":"small_caps","children":[{"type":"text","value":""}]},{"type":"text","value":" word"}]}"#,
        "{* word*}\n",
        &["/children/0/children/0/children/0"],
    )?;
    check(
        r#"{"type":"strong","children":[{"type":"text","value":"word "},{"type":"small_caps","children":[{"type":"text","value":""}]}]}"#,
        "{*word *}\n",
        &["/children/0/children/0/children/1"],
    )
}

#[test]
fn a_literal_mark_cannot_pair_across_a_flattened_edge() -> Result<(), Error> {
    check(
        r#"{"type":"small_caps","children":[{"type":"text","value":"/"},{"type":"strong","children":[{"type":"text","value":"c"},{"type":"small_caps","children":[{"type":"text","value":"/ "}]}]}]}"#,
        "\\/{*c/ *}\n",
        &[
            "/children/0/children/0",
            "/children/0/children/0/children/1/children/1",
        ],
    )
}

#[test]
fn verification_keeps_the_repairs_inside_the_pair() -> Result<(), Error> {
    check(
        r#"{"type":"small_caps","children":[{"type":"text","value":"/"},{"type":"strike","children":[{"type":"text","value":"/"},{"type":"underline","children":[{"type":"text","value":"/"},{"type":"strong","children":[{"type":"text","value":"hi"}]}]}]}]}"#,
        "\\/{~\\/{_\\/*hi*_}~}\n",
        &["/children/0/children/0"],
    )
}

#[test]
fn a_wrapper_needs_no_direct_text_for_verification() -> Result<(), Error> {
    for suffix in ["", r#",{"type":"text","value":""}"#] {
        let strike = r#"{"type":"strike","children":[{"type":"text","value":"/"},{"type":"underline","children":[{"type":"text","value":"/"},{"type":"strong","children":[{"type":"text","value":"hi"}]}]}]}"#;
        check(
            &format!(
                r#"{{"type":"text","value":"/"}},{{"type":"small_caps","children":[{strike}{suffix}]}}"#
            ),
            "\\/{~\\/{_\\/*hi*_}~}\n",
            &["/children/0/children/1"],
        )?;
    }
    Ok(())
}

#[test]
fn nested_highlight_takes_the_slash_escape_cc_8382() -> Result<(), Error> {
    check(
        r#"{"type":"small_caps","children":[{"type":"text","value":"a"},{"type":"underline","children":[{"type":"text","value":"a"},{"type":"highlight","children":[{"type":"text","value":"/"},{"type":"underline","children":[{"type":"text","value":"/"},{"type":"code","value":"x"}]}]}]}]}"#,
        "a{_a{=\\/{_\\/`x`_}=}_}\n",
        &["/children/0/children/0"],
    )
}

/// The text of a lost wrapper takes the backslashes it takes without the wrapper (carve#8612).
#[test]
fn a_mark_at_the_end_of_a_lost_wrapper_opens_nothing() -> Result<(), Error> {
    for (value, source) in [("*x* *", "\\*x* *\n"), ("/a/ /", "\\/a/ /\n")] {
        check(
            &format!(r#"{{"type":"small_caps","children":[{{"type":"text","value":"{value}"}}]}}"#),
            source,
            &["/children/0/children/0"],
        )?;
    }
    Ok(())
}

#[test]
fn an_earlier_wrapper_does_not_change_the_next_paragraph() -> Result<(), Error> {
    let first = r#"{"type":"paragraph","children":[{"type":"small_caps","children":[{"type":"text","value":"word"}]}]},"#;
    let second = r#"{"type":"paragraph","children":[{"type":"text","value":"x /a/ /b"}]}"#;
    let write = |prefix: &str| -> Result<String, Error> {
        let wire =
            format!(r#"{{"type":"document","astVersion":"3.0","children":[{prefix}{second}]}}"#);
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        Ok(Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())?
            .source)
    };
    assert_eq!(write(first)?, format!("word\n\n{}", write("")?));
    Ok(())
}

#[test]
fn a_rejected_extension_source_exposes_its_fallback_to_the_closing_mark() -> Result<(), Error> {
    use carve::api::{StandardExtension, WriterExtension};
    let options = WriteOptions::default()
        .with_writer_extensions([WriterExtension::Standard(StandardExtension::Tabs)]);
    for (pair, expected) in [("strong", "a\\\\{*c\n*}\n"), ("emphasis", "a\\\\{/c\n/}\n")] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0",
            "extensions":[{{"name":"ex.empty","version":"1","required":false,"slots":[]}}],
            "children":[{{"type":"paragraph","children":[
                {{"type":"text","value":"a\\"}},{{"type":"{pair}","children":[
                    {{"type":"text","value":"c"}},
                    {{"type":"inline_extension","name":"ex.empty","version":"1","children":[],
                      "source":{{"form":"inline","name":"empty","body":"x\n\ny"}},
                      "fallback":[{{"type":"soft_break"}}]}}
                ]}}
            ]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &options)?;
        let found = beside_the_list(&result.diagnostics);
        assert_eq!(result.source, expected);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found.first().and_then(|d| d.path.as_deref()),
            Some("/children/0/children/1/children/1")
        );
    }
    Ok(())
}

#[test]
fn a_space_before_the_closing_mark_needs_braces() -> Result<(), Error> {
    let source = check_language(
        r#"{"type":"strong","children":[{"type":"text","value":"x"},{"type":"small_caps","children":[{"type":"text","value":"b ","lang":"fr"}]}]}"#,
    )?;
    assert_eq!(source, "{*xb *}\n");
    Ok(())
}

#[test]
fn a_flattened_word_after_a_pair_requires_a_braced_pair() -> Result<(), Error> {
    for (pair, mark) in [("strong", "*"), ("emphasis", "/")] {
        let source = check_language(&format!(
            r#"{{"type":"{pair}","children":[{{"type":"text","value":"x ","lang":"fr"}}]}},{{"type":"small_caps","children":[{{"type":"text","value":"y"}}]}}"#
        ))?;
        assert_eq!(source, format!("{{{mark}x {mark}}}y\n"));
    }
    Ok(())
}

#[test]
fn empty_pairs_have_no_neighbors_to_check() -> Result<(), Error> {
    let pair = r#"{"type":"strong","children":[]},{"type":"emphasis","children":[]}"#;
    let input = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{}]}}]}}"#,
        [pair; 600].join(",")
    );
    let tree = decode_tree(&input, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "\n");
    assert_eq!(result.diagnostics.len(), 1200);
    for (index, entry) in result.diagnostics.iter().enumerate() {
        assert_eq!(entry.code, "structure-unspellable");
        let path = format!("/children/0/children/{index}");
        assert_eq!(entry.path.as_deref(), Some(path.as_str()));
    }
    Ok(())
}

#[test]
fn a_wrapped_pair_sees_the_word_outside_its_wrapper() -> Result<(), Error> {
    let source = check_language(
        r#"{"type":"small_caps","children":[{"type":"strong","children":[{"type":"text","value":"x ","lang":"fr"}]}]},{"type":"text","value":"y"}"#,
    )?;
    assert_eq!(source, "{*x *}y\n");
    Ok(())
}

#[test]
fn matching_marks_cannot_merge_through_a_wrapper() -> Result<(), Error> {
    let source = check_language(
        r#"{"type":"strong","children":[{"type":"text","value":"a"}]},{"type":"small_caps","children":[{"type":"strong","children":[{"type":"text","value":"b ","lang":"fr"}]}]}"#,
    )?;
    assert_eq!(source, "*a*{*b *}\n");
    Ok(())
}

#[test]
fn raw_marks_beside_their_own_delimiters_require_braces() -> Result<(), Error> {
    for (pair, mark) in [("strong", "*"), ("emphasis", "/")] {
        let source = check_language(&format!(
            r#"{{"type":"{pair}","children":[{{"type":"citation_group","raw":"{mark}x","children":[]}},{{"type":"text","value":"a ","lang":"fr"}}]}}"#
        ))?;
        assert_eq!(source, format!("{{{mark}{mark}xa {mark}}}\n"));
        check(
            &format!(
                r#"{{"type":"{pair}","children":[{{"type":"text","value":"x"}},{{"type":"abbreviation","key":"b{mark}","namespace":"abbr"}}]}}"#
            ),
            &format!("{{{mark}xb{mark}{mark}}}\n"),
            &["/children/0/children/0/children/1"],
        )?;
    }
    Ok(())
}

#[test]
fn a_pair_before_an_extension_sees_the_selected_spelling() -> Result<(), Error> {
    use carve::api::{StandardExtension, WriterExtension};
    let options = WriteOptions::default()
        .with_writer_extensions([WriterExtension::Standard(StandardExtension::Tabs)]);
    let wire = r#"{"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[
            {"type":"strong","children":[{"type":"text","value":"x"}]},
            {"type":"inline_extension","name":"ex.empty","version":"1","children":[],
             "fallback":[{"type":"text","value":"word"}],
             "source":{"form":"inline","name":"empty","body":"BODY"}}
        ]}]}"#;
    for (body, expected, paths) in [
        (r"x\n\ny", "{*x*}word\n", &["/children/0/children/1"][..]),
        ("x", "*x*:empty[x]\n", &[][..]),
    ] {
        let tree = decode_tree(&wire.replace("BODY", body), &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &options)?;
        let found = beside_the_list(&result.diagnostics);
        assert_eq!(result.source, expected);
        assert_eq!(found.len(), paths.len());
        for (entry, path) in found.iter().zip(paths) {
            assert_eq!(entry.code, "structure-unspellable");
            assert_eq!(entry.path.as_deref(), Some(*path));
        }
    }
    Ok(())
}

fn written(nodes: &str) -> Result<String, Error> {
    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}],
        "extensions":[{{"name":"ex.e","version":"1","required":false,"slots":[]}}]}}"#
    );
    let tree = decode_tree(&source, &TreeReadOptions::default())?;
    Ok(Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())?
        .source)
}

#[test]
fn a_mark_in_a_ruby_pair_or_a_fallback_needs_braces() -> Result<(), Error> {
    let ruby = |base: &str, annotation: &str| {
        format!(
            r#"{{"type":"ruby","pairs":[{{"type":"ruby_pair","base":[{{"type":"text","value":"{base}"}}],"annotation":[{{"type":"text","value":"{annotation}"}}]}}]}}"#
        )
    };
    let fallback = |value: &str, lang: &str| {
        format!(
            r#"{{"type":"inline_extension","name":"ex.e","version":"1","children":[],"fallback":[{{"type":"text","value":"{value}"}}]{lang}}}"#
        )
    };
    let french = r#","lang":"fr""#;
    for (content, expected) in [
        (ruby("x*", "y"), "{*x*(y)*}\n"),
        (ruby("x", "y* z"), "{*x(y* z)*}\n"),
        (ruby("x*.y", "z"), "{*x*.y(z)*}\n"),
        (ruby("(*a", "z"), "{*(*a(z)*}\n"),
        (fallback("x*", french), "{*x**}\n"),
        (fallback("x* y", french), "{*x* y*}\n"),
        (fallback("x*(y)", ""), "{*x*(y)*}\n"),
        // C2-I-053: a mark between words keeps the bare pair from forming.
        (ruby("a*b", "y"), "{*a*b(y)*}\n"),
        // A run neither opens nor closes a pair, and a brace behind one would close the outer pair early.
        (ruby("x** y**} z", "t"), "*x** y**} z(t)*\n"),
        (ruby("x**.", "y"), "*x**.(y)*\n"),
        // The mark of another pair.
        (ruby("x/", "y"), "*x/(y)*\n"),
    ] {
        let strong = format!(r#"{{"type":"strong","children":[{content}]}}"#);
        assert_eq!(written(&strong)?, expected, "{strong}");
        let html = Carve::new().render(expected, &RenderOptions::default())?;
        let html = html.trim_end();
        assert!(
            html.starts_with("<p><strong>") && html.ends_with("</strong></p>"),
            "{html}"
        );
    }
    let emphasis = format!(r#"{{"type":"emphasis","children":[{}]}}"#, ruby("x/", "y"));
    assert_eq!(written(&emphasis)?, "{/x/(y)/}\n");
    // A raw citation behind which the pair goes on (carve#8416).
    let citation = r#"{"type":"strong","children":[{"type":"text","value":"x"},{"type":"citation_group","raw":"b* c","children":[]}]}"#;
    assert_eq!(written(citation)?, "{*xb* c*}\n");
    let escaped = r#"{"type":"strong","children":[{"type":"citation_group","raw":"x\\* y**} z","children":[]}]}"#;
    assert_eq!(written(escaped)?, "*x\\* y**} z*\n");
    // A brace behind a mark would close the braced pair early, also in the next node, so the pair stays bare.
    for (first, second, expected) in [
        ("x*", "*} z", "*x**} z*\n"),
        ("x*", "} z", "*x*} z*\n"),
        ("x `a*b` y", "**} z", "*x `a*b` y**} z*\n"),
        ("a*\u{301}b", "**} z", "*a*\u{301}b**} z*\n"),
        // An escaped mark closes nothing.
        ("x* y ", r"\\*} z", "{*x* y \\*} z*}\n"),
    ] {
        let raw = |raw: &str| format!(r#"{{"type":"citation_group","raw":"{raw}","children":[]}}"#);
        let strong = format!(
            r#"{{"type":"strong","children":[{},{}]}}"#,
            raw(first),
            raw(second)
        );
        assert_eq!(written(&strong)?, expected);
    }
    let apart = r#"{"type":"strong","children":[{"type":"citation_group","raw":"x*","children":[]},{"type":"text","value":" word "},{"type":"citation_group","raw":"} z","children":[]}]}"#;
    assert_eq!(written(apart)?, "{*x* word } z*}\n");
    // An empty emphasis writes nothing, so the mark and the brace are adjacent.
    let empty = r#"{"type":"strong","children":[{"type":"citation_group","raw":"x*","children":[]},{"type":"citation_group","raw":"*","children":[]},{"type":"emphasis","children":[]},{"type":"citation_group","raw":"} z","children":[]}]}"#;
    assert_eq!(written(empty)?, "*x**} z*\n");
    Ok(())
}
