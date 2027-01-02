//! The Rust engine of the Carve 0.2 markup language: parse, resolve, render
//! HTML, format, lint, import (HTML, Markdown, GFM, Djot, `BBCode`) and export
//! (Markdown, plain text, ANSI). The crate is published as `carve-lang` and
//! imported as `carve`.
//!
//! The public library is the module [`api`]: the calls of `tooling.md`,
//! typed errors, option validation, the writer registry, the extension host
//! and the JSON boundary for bindings. [`export`] holds the Markdown,
//! plain-text and ANSI writers. Every other module and item of the crate root
//! is an engine internal that the engine's own tests reach; it is hidden from
//! the documentation and may change without notice.
//!
//! ```
//! use carve::api::{self, RenderOptions};
//!
//! let html = api::render("Hello *world*", &RenderOptions::default())?;
//! assert_eq!(html, "<p>Hello <strong>world</strong></p>");
//! # Ok::<(), carve::api::Error>(())
//! ```
//!
//! Upgrading from carve-lang 0.1: `docs/rust-engine-reference.md` maps the 0.1 calls, and
//! `docs/migrating-from-0.1.md` in the repository maps the rest of the 0.1
//! crate root and lists the results that change.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]
// No panics on any input: the quality bar of the stage, enforced.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo
)]
// Parser offsets and byte markers are clearer as short names in their local scopes.
#![allow(clippy::many_single_char_names)]
// Generated schema literals use their source formatting.
#![allow(clippy::unreadable_literal)]
// Three parser states require distinct nested option values.
#![allow(clippy::option_option)]
// Generated AST constructors preserve their current field grouping.
#![allow(clippy::inconsistent_struct_constructor)]
// Existing short names and range expressions are intentional in parser and schema code.
#![allow(
    clippy::similar_names,
    clippy::inefficient_to_string,
    clippy::range_plus_one
)]

pub mod api;
pub mod export;
#[cfg(feature = "unstable-profile")]
pub mod profile;

// The `carve` command line; the binary target is one call of it. It keeps
// the lint level it had as the binary crate, outside the library's no-panic
// bar for engine code.
#[cfg(feature = "fs")]
#[allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::field_reassign_with_default
)]
mod command_line;

/// Runs the `carve` command line (`tooling.md`) on `arguments`, the
/// arguments after the program name. It reads and writes the standard
/// streams and files as the command does and returns the command's exit
/// status; it never ends the process. The `carve` binary is this call on
/// `std::env::args_os().skip(1)`.
#[cfg(feature = "fs")]
pub fn run_command_line<I>(arguments: I) -> std::process::ExitCode
where
    I: IntoIterator,
    I::Item: Into<std::ffi::OsString>,
{
    command_line::run(arguments.into_iter().map(Into::into))
}

/// Declares engine modules: private, and public (hidden) only under
/// `cfg(carve_internal)`, which build.rs sets in a checkout that has `tests/`
/// so the engine's own tests reach them. The published package has no
/// `tests/`, so a downstream build sees only `api`, `export`, `profile` and
/// `run_command_line`.
/// The private form keeps `dead_code` on: CI's public-view clippy step fails on
/// an engine function nothing in the library calls (test-only helpers are
/// `#[cfg(any(test, carve_internal))]`).
macro_rules! engine_modules {
    ($($(#[$attr:meta])* $name:ident;)*) => {$(
        $(#[$attr])*
        #[cfg(carve_internal)]
        #[doc(hidden)]
        pub mod $name;
        $(#[$attr])*
        #[cfg(not(carve_internal))]
        #[allow(unreachable_pub)]
        mod $name;
    )*};
}

engine_modules! {
    ast;
    attr;
    block;
    chars;
    diagnostic;
    hash;
    html;
    include;
    inline;
    lint;
    options;
    reader;
    resolve;
    snippet;
    source;
    tables;
    tree;
    engine;
}

mod arena;
mod canonical_json;
mod canonical_speller;
mod entry_order;
mod fast_plain;
mod fence_line_options;
mod gfm_anchors;
mod heading_shift;
mod import;
#[rustfmt::skip]
mod jotdown;
mod label_keys;
mod labels;
mod option_names;
mod owned_str;
mod pair_marks;
mod percentage;
mod quote_rule;
mod render_service;
mod scoped;
pub(crate) mod shared_value;
mod social;
mod syntax;
mod tree_number;
mod tree_paths;
// The read-only tree view the lint rules and the writer read.
mod view;
// The canonical Carve writer (`writer.md`), reached through `api`.
mod write;

static STANDARD_SPELLER: canonical_speller::Standard = canonical_speller::Standard;

// The root calls of `engine`, as the crate and (under `carve_internal`) the
// engine's tests name them.
#[cfg(carve_internal)]
pub use engine::*;
#[cfg(not(carve_internal))]
#[allow(clippy::wildcard_imports)]
pub(crate) use engine::*;

// The examples in the README and the engine reference run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
#[cfg(doctest)]
#[doc = include_str!("../docs/rust-engine-reference.md")]
struct EngineReferenceExamples;
