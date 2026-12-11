#![no_main]
//! BBCode import, then the canonical writer on the imported tree.

use carve::api::{Carve, ImportFormat, ImportOptions, WriteOptions};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > carve_fuzz::MAX_INPUT {
        return;
    }
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };
    let carve = Carve::new();
    let opts = {
        let mut value = ImportOptions::new(ImportFormat::Bbcode);
        value.strict_losses = false;
        value
    };
    let Ok(imported) = carve.import_document(input, &opts) else {
        return;
    };
    let _ = carve.write_with_diagnostics(&imported.tree, &WriteOptions::default());
});
