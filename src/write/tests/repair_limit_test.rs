use super::*;
use crate::view::Arr;

#[test]
fn exhausted_repair_budget_reports_writer_refused() {
    let pool = typed_arena::Arena::new();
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
    let pool = typed_arena::Arena::new();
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
