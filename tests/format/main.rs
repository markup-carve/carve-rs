// Integration tests grouped by area to share one Cargo test executable.
mod attribute_list_boundary_fmt;
mod finding_order_8598;
mod footnote_table_wraps;
mod format_fields_8276;
mod include_path_6544;
mod multiline_comment_equals_5834;
mod multiline_comment_repair_8059;
mod plus_open_fence_7873;
mod row_continuation_fmt;
mod table_wraps_6101;
mod writer_brace_5765;
#[path = "../support/written_source.rs"]
mod written_source;
