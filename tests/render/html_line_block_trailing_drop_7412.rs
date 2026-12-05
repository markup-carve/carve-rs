use carve::api::ImportOptions;

const OPEN: &str = r#"<div class="line-block" data-carve-line-block="">"#;

fn import(input: &str, raw_html: bool) -> carve::api::Imported {
    let options = {
        let mut value = ImportOptions::default();
        value.raw_html = raw_html;
        value
    };
    carve::api::import_document(input, &options).unwrap()
}

fn entries(input: &str) -> Vec<(String, Option<String>, usize, usize)> {
    import(input, false)
        .diagnostics
        .iter()
        .map(|e| {
            let range = e.range.as_ref().unwrap();
            (
                e.code.to_string(),
                e.foreign_type.clone(),
                range.start_offset,
                range.end_offset,
            )
        })
        .collect()
}

#[test]
fn carve_7412_keeps_the_hard_break_of_a_br_followed_only_by_a_dropped_comment() {
    let input = format!("{OPEN}<p>z<br><!--c--></p></div>");
    assert_eq!(import(&input, false).source, "::: |\nz\\\n:::\n");
    assert_eq!(
        entries(&input),
        vec![(
            "import-element-dropped".into(),
            Some("#comment".into()),
            57,
            65
        )]
    );
    for body in ["z<br><!--c--> ", "z<br><wbr>", "z<br> <!--c-->\n<wbr>"] {
        let input = format!("{OPEN}<p>{body}</p></div>");
        assert_eq!(import(&input, false).source, "::: |\nz\\\n:::\n", "{body}");
    }
}

#[test]
fn keeps_a_comment_kept_with_raw_html_as_the_next_line() {
    let input = format!("{OPEN}<p>z<br><!--c--></p></div>");
    assert_eq!(
        import(&input, true).source,
        "::: |\nz\n`<!--c-->`{=html}\n:::\n"
    );
}

#[test]
fn keeps_a_snippet_carrier_on_a_dropped_or_raw_element_as_the_next_line() {
    for tag in ["wbr", "script"] {
        let close = if tag == "wbr" { "" } else { "X</script>" };
        let input = format!(
            "<template data-carve-snippets>{{$v}}: X</template>{OPEN}<p>z<br><{tag} data-carve-snippet=\"1:inline:$v\">{close}</p></div>"
        );
        assert_eq!(
            import(&input, false).source,
            "{$v}: X\n\n::: |\nz\n{{ $v }}\n:::\n",
            "{tag}"
        );
    }
}

#[test]
fn ends_the_stanza_at_a_carrier_the_import_ignores() {
    let input = format!(
        "<template data-carve-snippets>{{$v}}: X</template>{OPEN}<p><span data-carve-snippet=\"1:inline:$v\">X</span>z<br><wbr data-carve-snippet=\"1:inline:$v\"></p></div>"
    );
    assert_eq!(
        import(&input, false).source,
        "{$v}: X\n\n::: |\n{{ $v }}z\\\n:::\n"
    );
}
