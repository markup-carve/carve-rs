#![no_main]
//! ProseMirror JSON to a checked tree, then the canonical writer and the way back.

use carve::api::prosemirror::{
    ProseMirrorInput, ProseMirrorOptions, from_prosemirror, to_prosemirror,
};
use carve::api::{Carve, WriteOptions};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > carve_fuzz::MAX_INPUT {
        return;
    }
    let Ok(json) = std::str::from_utf8(data) else {
        return;
    };
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let Ok(imported) = from_prosemirror(&carve, ProseMirrorInput::Json(json), &options) else {
        return;
    };
    let _ = carve.write_with_diagnostics(&imported.tree, &WriteOptions::default());
    let _ = to_prosemirror(&carve, &imported.tree, &options);
});
