use carve::api::{Carve, FormatOptions};

#[test]
fn empty_continuation_in_task_item_survives_second_format() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    let input = "- [ ] ||\n      + |\n";
    let expected = "- [ ] | |\n  + |\n";
    let once = carve.format(input, &opts).unwrap();
    assert_eq!(once, expected);
    assert_eq!(carve.format(once.as_str(), &opts).unwrap(), expected);
}

#[test]
fn continuation_facts_follow_the_marker_in_changing_prefixes() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for input in [
        "- | a |\n  + |\n",
        "> - [ ] | a |\n>   + |\n",
        "- [ ] | a |\n  + |\n",
        "- [ ] | 0 |\n  + y |\n",
    ] {
        let once = carve.format(input, &opts).unwrap();
        assert!(once.contains("+ "), "{input:?}: {once:?}");
        let twice = carve.format(once.as_str(), &opts).unwrap();
        assert_eq!(twice, once, "{input:?}");
    }
}

#[test]
fn plus_in_footnote_label_does_not_steal_table_marker() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    let input = "[^a+b]: | x |\n        + y |\n\nRef [^a+b].\n";
    let expected = "[^a+b]: | x |\n  + y |\n\nRef [^a+b].\n";
    let once = carve.format(input, &opts).unwrap();
    assert_eq!(once, expected);
    assert_eq!(carve.format(once.as_str(), &opts).unwrap(), expected);
}

#[test]
fn pipe_in_table_attribute_does_not_steal_row_marker() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for input in [
        "{title=\"p|q\"}\n| a |\n+ b |\n",
        "{title=\"p|q\"}\n| a |\n+ |\n",
    ] {
        let once = carve.format(input, &opts).unwrap();
        assert!(once.contains("+ "), "{input:?}: {once:?}");
        assert_eq!(carve.format(once.as_str(), &opts).unwrap(), once);
    }
}

#[test]
fn caption_text_does_not_supply_table_continuation_facts() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for input in [
        "| a |\n^ x + y\n",
        "| a |\n^ x + | y\n",
        "| a |\n+ b |\n^ x + y\n",
        "> | a |\n> ^ x + y\n",
    ] {
        let once = carve.format(input, &opts).unwrap();
        assert_eq!(once, input, "{input:?}");
        assert_eq!(carve.format(once.as_str(), &opts).unwrap(), once);
    }
    let input = "|= H |= J |\n+ |\n^ a | b\n";
    let expected = "|= H |= J |\n+ | |\n^ a | b\n";
    let once = carve.format(input, &opts).unwrap();
    assert_eq!(once, expected);
    assert_eq!(carve.format(once.as_str(), &opts).unwrap(), expected);
}

#[test]
fn fuzz_caption_input_is_stable() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    // The original fmt fuzz input for #4550, after UTF-8 decoding.
    let input = "|= Name\0=={>}       |\n^ Table #\x01\0+\0: Drinks";
    let once = carve.format(input, &opts).unwrap();
    assert!(!once.contains("+ |"), "{once:?}");
    assert_eq!(carve.format(once.as_str(), &opts).unwrap(), once);
}

#[test]
fn terminal_hard_break_in_wrapped_cell_is_stable() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for (input, expected) in [
        (
            "|= | < a | < |\n+ \\ | | c |\n",
            "|= \\  | < a | < |\n+ | | c |\n",
        ),
        // C2-W-067, carve#7898: the fragment stays on the continuation row the record names.
        ("|= a |\n+ | ba\\  |\n", "|= a |= |\n+ | ba\\  |\n"),
    ] {
        let once = carve.format(input, &opts).unwrap();
        assert_eq!(once, expected, "input: {input:?}");
        assert_eq!(carve.format(&once, &opts).unwrap(), once);
    }
}

#[test]
fn thousand_wrapped_hard_break_cells_are_fixed_points() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for depth in 0..10 {
        let prefix = "> ".repeat(depth);
        for head in 0..10 {
            for body in 0..10 {
                let input = format!("{prefix}|= h{head} |\n{prefix}+ | b{body}\\  |\n");
                let once = carve.format(&input, &opts).unwrap();
                let twice = carve.format(&once, &opts).unwrap();
                assert_eq!(twice, once, "input: {input:?}");
            }
        }
    }
}

#[test]
fn aligned_wrapped_hard_break_cells_are_fixed_points() {
    let carve = Carve::new();
    let mut opts = FormatOptions::default();
    opts.align_tables = true;
    for input in ["|= | < a | < |\n+ \\ | | c |\n", "|= a |\n+ | ba\\  |\n"] {
        let once = carve.format(input, &opts).unwrap();
        assert_eq!(carve.format(&once, &opts).unwrap(), once);
    }
}

#[test]
fn hard_break_ending_a_continuation_fragment_keeps_the_rows_7898() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for (input, expected) in [
        (
            "|= a |\n+ | ba|= a |\n+ | ba\\  \\  |\n",
            "|= a |= |= |\n+ | ba | = a |\n+ | ba\\  \\  | |\n",
        ),
        (
            "| a | |\n+ | c |\n+ | d\\ |\n",
            "| a | |\n+ | c |\n+ | d\\  |\n",
        ),
        (
            "| a | b |\n+ | c\\ |\n+ | d |\n",
            "| a | b |\n+ | c\\ |\n+ | d |\n",
        ),
        (
            "| a | b |\n+ | \\ |\n+ | d |\n",
            "| a | b |\n+ | \\ |\n+ | d |\n",
        ),
        (
            "> | a | b |\n> +  z\\  \\  |\n> + ba |\n",
            "> | a | b |\n> + z\\  \\ | |\n> + ba | |\n",
        ),
    ] {
        let once = carve.format(input, &opts).unwrap();
        assert_eq!(once, expected, "input: {input:?}");
        assert_eq!(carve.format(&once, &opts).unwrap(), once);
    }
}
