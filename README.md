# carve-rs

[![CI](https://github.com/markup-carve/carve-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/markup-carve/carve-rs/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![crates.io](https://img.shields.io/crates/v/carve-lang)](https://crates.io/crates/carve-lang)
[![docs.rs](https://img.shields.io/docsrs/carve-lang)](https://docs.rs/carve-lang)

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

## Documentation

- [Carve documentation](https://markup-carve.github.io/carve/)
- [Rust API reference](https://docs.rs/carve-lang)
- [Rust engine reference](docs/rust-engine-reference.md)
- [Migration from 0.1](docs/migrating-from-0.1.md)
