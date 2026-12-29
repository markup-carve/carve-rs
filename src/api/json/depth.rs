//! carve-rs#5848: the nesting gate in front of every JSON call. `serde_json`
//! reads and drops a `Value` recursively, so depth decides the stack.

use super::{Error, Includes, error_reply};
use serde_json::json;

/// `serde_json`'s default nesting bound; a request within it reads on the
/// caller's thread.
const SHALLOW_DEPTH: usize = 128;

/// The tree reader's bound (C2-A-171) plus the request levels above a tree,
/// at most three (`/patch/N/value`).
const REQUEST_DEPTH: usize = crate::reader::JSON_DEPTH + 3;

const STACK_PER_LEVEL: usize = 4 * 1024;
const MIN_STACK: usize = 8 * 1024 * 1024;

pub(super) fn call_in(request: &str, includes: Option<Includes>) -> String {
    let depth = json_depth(request.as_bytes(), REQUEST_DEPTH);
    if depth > REQUEST_DEPTH {
        let e = Error::option("request", "JSON request nesting exceeds the limit");
        return json!({ "error": error_reply::encode(&e) }).to_string();
    }
    // Reading and dropping a `Value` recurse once per level.
    if depth <= SHALLOW_DEPTH || cfg!(target_family = "wasm") {
        return super::call_read(request, includes);
    }
    // About 4 KiB of stack per level, so a modestly deep request reserves
    // little; the bound itself takes the 128 MiB of the tree readers.
    let stack = (depth * STACK_PER_LEVEL).max(MIN_STACK);
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, || super::call_read(request, includes))
            .ok()
            .and_then(|t| t.join().ok())
            .unwrap_or_else(|| {
                let e = Error::option("request", "the call failed");
                json!({ "error": error_reply::encode(&e) }).to_string()
            })
    })
}

/// The deepest nesting of JSON text, counted no further than `cap + 1`.
pub(in crate::api) fn json_depth(bytes: &[u8], cap: usize) -> usize {
    let (mut depth, mut max, mut at) = (0usize, 0usize, 0usize);
    while let Some(&b) = bytes.get(at) {
        at += 1;
        match b {
            b'"' => at = string_end(bytes, at),
            b'[' | b'{' => {
                depth += 1;
                if depth > max {
                    max = depth;
                    if max > cap {
                        break;
                    }
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

/// The index behind the closing quote of a string whose content starts at `at`.
pub(in crate::api) fn string_end(bytes: &[u8], mut at: usize) -> usize {
    while let Some(found) = bytes
        .get(at..)
        .and_then(|rest| memchr::memchr2(b'"', b'\\', rest))
    {
        at += found;
        if bytes.get(at) == Some(&b'"') {
            return at + 1;
        }
        at += 2;
    }
    bytes.len()
}
