use super::{CodeReadback, SourceScope, node};
use crate::view::V;

#[test]
fn enabled_tabs_claims_keep_code_paths_in_the_body_slot() {
    let readback = CodeReadback::new(SourceScope::default(), vec!["carve.tabs".into()]);
    let source = ":::: tabs\n::: tab \"A\"\n- a\n  1\\. ` 1. `\n:::\n::::\n";
    let path = "/children/0/slots/tabs/0/slots/body/0/children/0/children/0/children/3/value";
    let value = readback.inspect(source, |doc| {
        node::pointer(doc, path)
            .and_then(V::as_str)
            .map(str::to_string)
    });
    assert_eq!(value.flatten().as_deref(), Some(" 1. "));
}
