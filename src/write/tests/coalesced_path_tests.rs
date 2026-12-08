use super::{Coalesced, coalesce_plain_text};
use serde_json::json;

#[test]
fn paths_of_following_and_nested_nodes_survive_text_coalescing() {
    let mut tree = json!({"children": [
        {"type":"text","value":"a"}, {"type":"text","value":"b"},
        {"children": [{"type":"text","value":"c"}, {"type":"text","value":"d"}, {"type":"strong"}]}
    ]});
    let mut kept = std::collections::HashMap::new();
    let mut offsets = std::collections::HashMap::new();
    coalesce_plain_text(&mut tree, "", &mut kept, &mut offsets);
    let paths = Coalesced { kept, offsets };
    assert_eq!(paths.forward("/children/1"), "/children/0");
    assert_eq!(paths.offsets.get("/children/1"), Some(&1));
    assert_eq!(
        paths.forward("/children/2/children/2"),
        "/children/1/children/1"
    );
    assert_eq!(paths.offsets.get("/children/2/children/1"), Some(&1));
    assert_eq!(
        paths.remap("/children/1/children/1/type"),
        "/children/2/children/2/type"
    );
}
