// Integration tests grouped by area to share one Cargo test executable.
#[path = "../support/cli_stdin.rs"]
mod cli_stdin;
mod code_quote_8873;
#[path = "../support/common.rs"]
mod common;
mod extension_slots_6515;
mod headings_8925;
#[path = "../support/holds.rs"]
mod holds;
mod include_absolute_option;
mod include_chain_8983;
mod include_chain_copies_8925;
mod include_chain_readers_6517;
mod include_clauses;
mod include_colon_run_9041;
mod include_findings_rs_pa;
mod include_footnotes_8826;
mod include_reference_scope;
mod include_security;
mod include_vectors;
mod included_by_6812;
mod losses_with_extensions_6321;
mod resolve_examples;
mod snippet_files_6551;
mod snippet_files_8925;
mod titles_8925;
mod tree_render_includes;
