//! A block that interrupts after a nested list may stay tight in its parent item.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

#[test]
fn a_fence_after_a_nested_list_stays_tight() {
    let source = "- outer\n  - head\n\n    ```\n    a\n  ```\n\n- next\n";
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert_eq!(
        output,
        "- outer\n\n  - head\n    ```\n    a\n    ```\n  ```\n  ```\n\n- next\n"
    );
}
