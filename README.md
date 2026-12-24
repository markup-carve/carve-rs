# carve-rs

[![CI](https://img.shields.io/github/actions/workflow/status/markup-carve/carve-rs/engine.yml?branch=main&label=CI)](https://github.com/markup-carve/carve-rs/actions/workflows/engine.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![crates.io](https://img.shields.io/crates/v/carve-lang)](https://crates.io/crates/carve-lang)
[![docs.rs](https://img.shields.io/docsrs/carve-lang)](https://docs.rs/carve-lang)
[![Downloads](https://img.shields.io/crates/d/carve-lang)](https://crates.io/crates/carve-lang)
[![Minimum Rust version](https://img.shields.io/crates/msrv/carve-lang)](Cargo.toml)

carve-rs is the Rust parser, renderer, and tooling for the [Carve markup language](https://markup-carve.github.io/carve/). It provides the `carve-lang` crate and the `carve` command for Rust developers and command-line users.

## Install

```sh
cargo add carve-lang
```

Rust 1.89 or newer is required. The crate is imported as `carve`. Its `fs` feature is enabled by default and is required for the command and file includes. Disable default features for hosts that supply their own include resolver.

## Usage

```rust
use carve::api::{self, ParseOptions, RenderOptions};

fn main() -> Result<(), api::Error> {
    let opts = RenderOptions::default();
    let html = api::render("Hello *world*", &opts)?;
    println!("{html}");

    let tree = api::parse("# Title", &ParseOptions::default())?;
    println!("{}", api::encode_tree(&tree));
    Ok(())
}
```

## Semantic Git diffs and merges with carve-rs

With the carve-rs executable on your PATH, run `carve git --help` to check availability. Add this line to the repository's `.gitattributes` (or to `.git/info/attributes` for a private setup).

```gitattributes
*.crv diff=carve merge=carve
```

Run these commands once in each clone. Installing Carve or committing attributes alone does not configure Git to run a program.

```sh
git config --local diff.carve.command 'carve git diff'
git config --local merge.carve.driver 'carve git merge --markers %O %A %B %P'
```

Try `git diff -- "chapter one.crv"`. Git supplies the path and two file, object ID and mode triples. The driver treats a missing side as empty and prints ordered tree changes with short previews. Rewrapping prose or changing indentation without changing the tree produces no output. Hard breaks, link targets and code whitespace still count. Both equal and changed comparisons return 0. Git still tracks bytes for status, exit codes and storage. Hosting sites keep their own diffs. Use `git diff --no-ext-diff` for a text patch.

Git passes the base, ours, theirs and display path as `%O %A %B %P`. Independent edits merge automatically. The driver preserves our bytes if the result already matches, otherwise it checks that canonical source reparses to the merged tree before replacing `%A`. Only core syntax participates.

A conflict returns 1 and reports the reason and tree path. With `--markers`, the file contains both complete versions between Git markers. Omit that option to leave our file intact. Inspect the base, ours and theirs with `git show ":1:chapter one.crv"`, `git show ":2:chapter one.crv"` and `git show ":3:chapter one.crv"`. Resolve the content, remove any markers, then run `git add -- "chapter one.crv"` and `git merge --continue`. Driver errors return 2 and leave our file intact.

## Documentation

- [Carve documentation](https://markup-carve.github.io/carve/)
- [Rust API reference](https://docs.rs/carve-lang)
- [Rust engine reference](docs/rust-engine-reference.md)
- [Migration from 0.1](docs/migrating-from-0.1.md)
