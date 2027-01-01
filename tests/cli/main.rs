#[path = "../support/cli_stdin.rs"]
mod cli_stdin;
// Integration tests grouped by area to share one Cargo test executable.
mod cli_4969_4970;
mod cli_candidate18;
mod cli_clause_cases;
mod cli_extension_parity;
mod cli_fix_counts_6931;
mod cli_fix_pass_next2;
mod cli_fmt_invalid_bytes_5133;
mod cli_import_assessments_7059;
mod cli_import_help_6930;
mod cli_lint_option_types_5334;
mod cli_llms;
mod cli_next2;
mod cli_non_utf8_argument;
mod cli_parity_4934_4937;
mod cli_quote_locale;
mod cli_render_to_carve;
mod cli_standard_extensions;
mod cli_surface_7840;
mod cli_top_level_help_5101;
#[path = "../support/common.rs"]
mod common;
mod content_kept_in_views;
mod deep_tree_json;
mod fix_code_8907;
mod fix_keeps_lint_default_6523;
mod fix_references_8817;
mod fix_separator_row_8881;
mod fix_snippet_heading_id_7619;
mod fix_uneven_bullets_8985;
#[path = "../support/holds.rs"]
mod holds;
mod id_prefix_7301;
mod import_bbcode_bytes;
mod include_root_7871;
mod label_fix_8810;
mod lint_included_from_7929;
mod output_alias_5839;
mod output_kept;
mod render_view_7414;
mod semantic_name_fixes_7781;
mod semantic_name_includes_7781;
mod strict_excess_cells_9004;
mod strict_render_losses_8386;
mod strict_span_losses_8930;
mod url_policy_two_lists_6382;
