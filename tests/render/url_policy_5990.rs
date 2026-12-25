//! C2-H-128: an empty policy object selects the default deny list.

use carve::api::{json::call, prosemirror::ProseMirrorOptions};
use serde_json::json;

#[test]
fn empty_policy_uses_default_destinations_and_losses() {
    let source = "[x](file:guide)\n";
    let request = json!({"call":"render", "source":source, "options":{"urlPolicy":{}}});
    assert_eq!(
        call(&request.to_string()),
        r#"{"ok":{"html":"<p><a href=\"\">x</a></p>"}}"#
    );

    for source in [source, "![x](file:guide)", "[x](https://example.org)"] {
        let mut request = json!({"call":"renderWithDiagnostics", "source":source});
        let default = call(&request.to_string());
        request["options"] = json!({"urlPolicy":{}});
        assert_eq!(call(&request.to_string()), default);
    }
}

#[test]
fn empty_lists_still_select_explicit_policies() {
    let allow = json!({"call":"render", "source":"[x](https://example.org)", "options":{"urlPolicy":{"allow":[]}}});
    let deny =
        json!({"call":"render", "source":"[x](file:guide)", "options":{"urlPolicy":{"deny":[]}}});
    assert_eq!(
        call(&allow.to_string()),
        r#"{"ok":{"html":"<p><a href=\"\">x</a></p>"}}"#
    );
    assert_eq!(
        call(&deny.to_string()),
        r#"{"ok":{"html":"<p><a href=\"file:guide\">x</a></p>"}}"#
    );
}

#[test]
fn editor_bridge_shares_the_policy_reader() {
    let options = ProseMirrorOptions::from_json(&json!({"urlPolicy":{}})).expect("default policy");
    assert_eq!(options.url_policy, ProseMirrorOptions::default().url_policy);
    for policy in [
        json!({"extra":[]}),
        json!({"allow":[], "deny":[]}),
        json!({"deny":[1]}),
    ] {
        assert!(ProseMirrorOptions::from_json(&json!({"urlPolicy":policy})).is_err());
    }
}
