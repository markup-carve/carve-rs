use super::*;
use crate::view::Arr;

#[test]
fn exhausted_repair_budget_reports_writer_refused() {
    let pool = crate::Arena::new();
    let mut writer = Writer::new(&pool, false);
    writer.lines.push("x".into());
    let group =
        [serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "x"}]})];
    writer.work_limit = 0;
    writer.work_cap = 0;
    assert!(!stage_b::may_parse(&mut writer, Arr::Json(&group), true));
    assert_eq!(
        writer.sp.losses.first().map(|loss| loss.code),
        Some("writer-refused")
    );
}

#[test]
fn budget_does_not_grow_with_the_written_length() {
    let pool = crate::Arena::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = 3;
    writer.work_cap = 3;
    writer.written_chars = 40_000;
    writer.lines.push("xyz".into());
    let group =
        [serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "xyz"}]})];
    assert!(!stage_b::may_parse(&mut writer, Arr::Json(&group), true));
    assert_eq!(writer.work_limit, 3);
}

#[test]
fn lint_does_not_retry_a_refused_group() {
    let source = "<a> *abc\n";
    let arena = crate::Arena::for_input(source);
    let doc = crate::parse_resolved_in(source, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = 0;
    writer.work_cap = 0;
    write_document(&mut writer, V::Doc(&doc));
    assert_eq!(writer.sp.losses.len(), 1);
    assert_eq!(
        writer.sp.losses.first().map(|loss| loss.code),
        Some("writer-refused")
    );
}

#[test]
fn a_spent_budget_compares_no_retried_spelling() {
    let pool = crate::Arena::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = 3;
    writer.work_cap = 3;
    let (kept, kept_reads) = (typed_arena::Arena::new(), Reads::default());
    let reads = GroupReads {
        kept: &kept,
        reads: &kept_reads,
    };
    let group =
        [serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "a"}]})];
    let group = Arr::Json(&group);
    let (better, worse) = (("a\n".to_string(), 1), ("b\n".to_string(), 1));
    assert!(!groups::loses_less(
        &mut writer,
        group,
        better.clone(),
        worse.clone(),
        reads
    ));
    assert_eq!(writer.work_chars, 0);
    writer.work_limit = 4;
    writer.work_cap = 4;
    assert!(groups::loses_less(&mut writer, group, better, worse, reads));
}

/// carve#8903: the report of a comment in front of the rows of a table takes no refusal back.
#[test]
fn a_refused_table_behind_a_comment_stays_refused() {
    let text = |value: &str| serde_json::json!({"type": "text", "value": value});
    let row = serde_json::json!({"type": "table_row", "children": [{"type": "table_cell", "header": false,
        "children": [{"type": "cell_paragraph", "children": [text("*a* [k][] *b*")]}]}]});
    let tree = serde_json::json!({"type": "document", "children": [
        {"type": "table", "columns": [{"type": "table_column"}], "children": [
            {"type": "comment", "form": "line", "value": "c"},
            {"type": "table_body", "children": [row]}]},
        {"type": "link_reference_definition", "namespace": "link", "key": "k", "href": "/u"}]});
    let write = |limit: usize| {
        let pool = Pool::new();
        let mut writer = Writer::new(&pool, false);
        writer.work_limit = limit;
        writer.work_cap = limit;
        write_document(&mut writer, V::Json(&tree));
        let codes: Vec<_> = writer.sp.losses.iter().map(|loss| loss.code).collect();
        (writer.work_chars, codes)
    };
    let (work, settled) = write(repair::WORK_FLOOR);
    assert_eq!(settled, ["structure-unspellable"]);
    for limit in 0..work {
        let (_, codes) = write(limit);
        assert!(codes.contains(&"writer-refused"), "{limit}: {codes:?}");
    }
}

/// C2-W-133: a reported-openers candidate that repeats the bulk candidate is charged only where the budget covers it.
#[test]
fn a_repeated_candidate_stays_in_the_budget() {
    let content = |value: &str| serde_json::json!([{"type": "text", "value": value}]);
    let tree = serde_json::json!({"type": "document", "children": [
        {"type": "table", "columns": [{"type": "table_column"}],
         "caption": {"type": "caption", "children": [
            {"type": "paragraph", "children": content("{k=\"{\"}")}]},
         "children": [{"type": "table_body", "children": [
            {"type": "table_row", "children": [{"type": "table_cell", "header": false, "children": [
                {"type": "cell_paragraph", "children": content("{k=\"{\"} 1")}]}]}]}]}]});
    let write = |limit: usize| {
        let pool = Pool::new();
        let mut writer = Writer::new(&pool, false);
        writer.work_limit = limit;
        writer.work_cap = limit;
        write_document(&mut writer, V::Json(&tree));
        writer.work_chars
    };
    let work = write(repair::WORK_FLOOR);
    assert!(work > 0);
    for limit in 0..work {
        assert!(write(limit) <= limit, "{limit}");
    }
}

/// The written form of `src` with a work budget of `limit`, and the work that it took.
fn format_within(src: &str, limit: usize) -> (String, usize) {
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let settings = Settings {
        layout: Some(facts::from_source(V::Doc(&doc), src)),
        fallback_source: Some(src.to_string()),
        ..Settings::default()
    };
    let pool = Pool::new();
    let written = entry::write_tree(V::Doc(&doc), &pool, &settings, limit, None);
    (written.source, written.spent)
}

/// C2-W-133: a step that skips a read of a known result charges what the read would.
#[test]
fn a_skipped_read_charges_what_the_read_would() {
    // The work with every read taken.
    for (table, work) in [
        ("| {k=\\\"{\"} 1 |\n^ {k=\\\"{\"}\n", 128),
        // The trial of the cell gives its backslash back.
        ("| \\!{k=\\\"{\"} 1 | x |\n^ {k=\\\"{\"}\n", 155),
        ("> {k=\\\"{\"} 1\n^ {k=\\\"{\"}\n", 143),
    ] {
        let written = format_within(table, repair::WORK_FLOOR);
        assert_eq!(written, (table.to_string(), work));
    }
}

/// C2-W-016: a trial that brings back a CR compares once more, which costs the charge of a second read.
#[test]
fn a_trial_that_restores_a_cr_charges_its_second_comparison() {
    for (cells, work) in [(1, 167), (2, 343), (33, 34543)] {
        let table = format!(
            "|{}\n^ {{k=\\\"{{\"}}\n",
            " [a](x \"a\rb\") |".repeat(cells)
        );
        let written = format_within(&table, repair::WORK_FLOOR);
        assert_eq!(written, (table, work));
    }
}

#[test]
fn a_table_with_a_misread_caption_leaves_the_budget_to_the_next_block() {
    let table = "| {k=\\\"{\"} 1 |\n^ {k=\\\"{\"}\n";
    let (written, _) = format_within(&format!("{table}\n<a> *abc\n"), 150);
    assert_eq!(written, format!("{table}\n\\<a> \\*abc\n"));
}
