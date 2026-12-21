use super::{CodeReadback, SourceScope, node};
use crate::view::V;

#[test]
fn typed_child_steps_preserve_pointer_fields_lists_and_indices() {
    let readback = CodeReadback::new(SourceScope::default(), Vec::new());
    let result = readback.inspect("> > x\n", |doc| {
        let path = "/children/0/children/0/children/0/children";
        let list = node::pointer(doc, path).and_then(V::as_array);
        assert_eq!(list.map(crate::view::Arr::len), Some(1));
        for index in ["", "+0", "00", "-1", "1", "~1", "18446744073709551616"] {
            assert!(node::pointer(doc, &format!("{path}/{index}")).is_none());
        }
        node::pointer(doc, &format!("{path}/0/value"))
            .and_then(V::as_str)
            .map(str::to_string)
    });
    assert_eq!(result.flatten().as_deref(), Some("x"));
}
