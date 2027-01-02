// Integration tests grouped by area to share one Cargo test executable.
#[path = "../support/cli_stdin.rs"]
mod cli_stdin;
#[path = "../support/common.rs"]
mod common;
#[path = "../support/holds.rs"]
mod holds;
mod include_absolute_option;
mod include_chain_8983;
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
mod tree_render_includes;
