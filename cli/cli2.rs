//! The 0.2 command-line contract in spec/0.2/tooling.md.
use crate::api::{
    self, Carve, Entry, FormatOptions, ImportOptions, LintOptions, RenderOptions, WriteOptions,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[path = "cli2_parts/fence_options_fix.rs"]
mod fence_options_fix;
#[path = "cli2_parts/fix_code.rs"]
mod fix_code;
#[path = "cli2_parts/fix_map.rs"]
mod fix_map;
#[path = "cli2_parts/fix_pass.rs"]
mod fix_pass;
#[path = "cli2_parts/fix_references.rs"]
mod fix_references;
#[path = "cli2_parts/flatten_definitions.rs"]
mod flatten_definitions;
#[path = "lint_llms.rs"]
mod lint_llms;
#[path = "cli2_parts/semantic_fix.rs"]
mod semantic_fix;

include!("cli2_parts/flags.rs");
include!("cli2_parts/report_paths.rs");
include!("cli2_parts/positions_commands.rs");
include!("cli2_parts/format_run.rs");
include!("cli2_parts/request_commands.rs");
include!("cli2_parts/run_extensions.rs");
