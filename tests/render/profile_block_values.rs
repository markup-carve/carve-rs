//! C2-H-165 preserves the inline value inside a degraded block.

use carve::options::{Profile, RenderOptions};

#[test]
fn raw_values_and_symbol_spellings_survive_a_degraded_quote() {
    let mut options = RenderOptions::default();
    options.profile = Profile::Minimal;
    let input = "> `<i>raw</i>`{=html}\n";
    assert_eq!(
        carve::render(input, &options),
        "<p>&gt; &lt;i&gt;raw&lt;/i&gt;</p>"
    );
    let siblings = "> `a & b`{=latex} :smile:";
    assert_eq!(
        carve::render(siblings, &options),
        "<p>&gt; a &amp; b :smile:</p>"
    );
}
