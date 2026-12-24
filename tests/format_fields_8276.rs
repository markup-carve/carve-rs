use carve::api::{ByteRange, Carve, FormatOptions};

#[test]
fn lost_fields_keep_their_original_bytes() {
    for (prefix, field) in [
        ("[k]: ", "u\r"),
        ("*[ABC]: ", "\0abc\r"),
        ("```\n", "\0a\r"),
        ("{.x}\n[a\\]b]:   ", "猫\\)b\r"),
        ("*[ABC]: ", "abcd\r"),
        ("text %% ", "hi\r"),
        ("| %%", "\r"),
        ("{.x}\n```php\n", "x\r"),
        ("```=html\n", "hello\r"),
        ("%%%\n", "hello\r"),
        ("> ```\r\n> ", "x\r\n> y\r"),
    ] {
        let source = format!("{prefix}{field}");
        for normalize in [false, true] {
            let mut opts = FormatOptions::default();
            opts.normalize = normalize;
            let result = Carve::new()
                .format_with_diagnostics(source.as_str(), &opts)
                .expect("format");
            let loss = result.diagnostics.last().expect("field loss");
            assert_eq!(loss.code, "field-unspellable");
            assert_eq!(
                loss.range,
                Some(ByteRange::new(prefix.len(), source.len())),
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_reference_uses_the_definition_in_either_order() {
    for (source, start) in [("[hi][k]\n\n[k]: u\r", 14), ("[k]: u\r \n\n[hi][k]", 5)] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        assert_eq!(result.diagnostics.len(), 2);
        for entry in result.diagnostics {
            assert_eq!(entry.range, Some(ByteRange::new(start, start + 2)));
        }
    }
}

#[test]
fn definition_tail_starts_after_a_crlf() {
    let result = Carve::new()
        .format_with_diagnostics("[k]: u\r\r\n {.a}", &FormatOptions::default())
        .expect("format");
    assert_eq!(result.diagnostics[0].range, Some(ByteRange::new(5, 7)));
}

#[test]
fn syntax_around_the_field_is_outside_the_range() {
    for (source, start, end) in [
        ("{title=\"[x]: z\"}\n[k]: u\r", 22, 24),
        ("*[ABC]: ab\n  cd\r", 8, 16),
        ("`abc\r\r\nxyz`{title=\"xyz\"}", 1, 10),
        ("```\nx\r\r\n\n```", 4, 8),
    ] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        let loss = result.diagnostics.last().expect("field loss");
        assert_eq!(loss.range, Some(ByteRange::new(start, end)), "{source:?}");
    }
}

#[test]
fn comment_openers_padding_and_nested_prefixes() {
    for (source, start, end) in [
        ("%%% hi\r", 4, 7),
        ("%%% hi\r\r\n%%%", 4, 7),
        ("> `a\r\r\n> >`", 3, 10),
        ("%% hi\r ", 3, 6),
        ("{title=\"\r*[X]: z\"}\n*[A]: x\r", 25, 27),
    ] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        let loss = result.diagnostics.last().expect("field loss");
        assert_eq!(loss.range, Some(ByteRange::new(start, end)), "{source:?}");
    }
}

#[test]
fn verbatim_fields_use_the_matching_closer() {
    for (source, start, end) in [
        ("`a\r\r\nx``y`", 1, 9),
        ("!`a\r\r\nx`", 2, 7),
        ("$`a\r\r\nx`", 2, 7),
        ("`a\r\r\nx`{=html}", 1, 6),
        ("---\nx\r\r\n---", 4, 6),
        ("{% abc\r\r\n %}", 3, 9),
    ] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        let loss = result.diagnostics.last().expect("field loss");
        assert_eq!(loss.range, Some(ByteRange::new(start, end)), "{source:?}");
    }
}

#[test]
fn original_bytes_survive_decoding_and_trimming() {
    for (source, start, end) in [
        (b"[k]: \xff\r".as_slice(), 5, 7),
        (b"\xff\n\n[k]: u\r".as_slice(), 8, 10),
        (b"`a\r  \nb`".as_slice(), 1, 7),
    ] {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        let loss = result.diagnostics.last().expect("field loss");
        assert_eq!(loss.range, Some(ByteRange::new(start, end)), "{source:?}");
    }
}

/// carve#8634: a lost `task` has the range of its box, not of the list item (C2-W-138).
#[test]
fn a_lost_task_has_the_range_of_its_box() {
    for (prefix, box_) in [
        ("- ", "[ ]"),
        ("1. ", "[x]"),
        ("> - ", "[-]"),
        ("é\n\n-{k=\"[ ]\"} ", "[X]"),
        ("- - ", "[?]"),
    ] {
        let source = format!("{prefix}{box_} \r");
        let result = Carve::new()
            .format_with_diagnostics(source.as_str(), &FormatOptions::default())
            .expect("format");
        let start = prefix.len();
        let losses: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| {
                let path = entry.path.as_deref().unwrap_or_default();
                (path.rsplit('/').next().unwrap_or_default(), entry.range)
            })
            .collect();
        assert_eq!(
            losses,
            [
                ("task", Some(ByteRange::new(start, start + 3))),
                ("value", Some(ByteRange::new(start + 4, start + 5))),
            ],
            "{source:?}"
        );
    }
}
