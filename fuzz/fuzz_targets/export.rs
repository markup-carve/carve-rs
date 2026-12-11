#![no_main]
//! The export writers: Markdown, plain text and ANSI (first byte).

use carve::api::{self, Carve, ParseOptions};
use carve::export::ExportOptions;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&sel, rest)) = data.split_first() else {
        return;
    };
    if rest.len() > carve_fuzz::MAX_INPUT {
        return;
    }
    let Ok(tree) = api::parse(rest, &ParseOptions::default()) else {
        return;
    };
    let target = ["markdown", "plain", "ansi"][usize::from(sel % 3)];
    let render = carve_fuzz::options(sel);
    let mut opts = ExportOptions::default();
    opts.smart_typography = render.smart_typography;
    opts.strict_losses = render.strict_losses;
    opts.url_policy = render.url_policy;
    opts.profile = render.profile;
    let _ = Carve::new().write_to(target, &tree, &opts);
});
