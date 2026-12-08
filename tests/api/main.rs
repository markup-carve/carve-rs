// Integration tests grouped by area to share one Cargo test executable.
mod api;
mod api_extensions;
mod api_migration_5474;
mod api_registry_5474;
mod api_spoiler_selection;
mod api_stage_options_5474;
mod api_standard;
mod api_std_blocks;
mod api_std_fenced;
mod api_std_navigation;
mod api_std_semantic_quotes;
mod api_std_tables;
mod ast_encoding;
mod ast_schema;
#[path = "../support/common.rs"]
mod common;
mod error_table_7850;
#[path = "../support/holds.rs"]
mod holds;
mod import_entry_5629;
mod include_region_7844;
mod incremental_error_kinds;
mod node_decode_routes_5520;
mod render_diff_6274;
mod render_view_7414;
mod rsapi3_api;
mod rsapi3_bugs;
mod rsapi3_hub;
mod rsapi3_import_losses;
mod rsapi3_migrate;
mod stream_and_session;
mod tree_numbers_6099;
mod tree_reader;
mod tree_render_loss_messages_5125;
mod tree_summary_5175;
mod tree_typography_6272;
mod typed_claim_5500;
