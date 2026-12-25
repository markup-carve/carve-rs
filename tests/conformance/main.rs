// Integration tests grouped by area to share one Cargo test executable.
mod clause_case_files;
mod clause_cases;
#[path = "../support/common.rs"]
mod common;
mod conformance;
mod equivalent;
#[path = "../support/holds.rs"]
mod holds;
mod html_examples;
mod inline_examples;
mod node_slot_coverage_7524;
mod oracle_extra;
mod parse_boundary;
mod registered_extension_clauses;
mod renderer_output_7839;
#[path = "../support/inline.rs"]
mod support;
