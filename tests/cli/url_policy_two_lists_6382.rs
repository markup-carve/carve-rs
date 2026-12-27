//! C2-H-128: a URL policy that is not one deny list or one allow list is refused.
use std::process::Command;

#[test]
fn a_malformed_url_policy_is_a_usage_error() {
    let both = "both a deny list and an allow list";
    let deny = "deny is not a list of strings";
    let allow = "allow is not a list of strings";
    let object = "not an object with a deny list or an allow list";
    for (policy, message) in [
        (r#"{"allow":["https"],"deny":["https"]}"#, both),
        (r#"{"allow":["https"],"deny":[]}"#, both),
        (r#"{"allow":[],"deny":["https"]}"#, both),
        (r#"{"allow":["https"],"deny":"x"}"#, deny),
        (r#"{"allow":["https"],"deny":null}"#, deny),
        (r#"{"deny":["https",5]}"#, deny),
        (r#"{"allow":[1]}"#, allow),
        (r#"{"allow":null,"deny":["https"]}"#, allow),
        (r#"{"deny":["https"],"x":1}"#, "unknown field x"),
        ("[]", object),
        ("null", object),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(["render", "--url-policy", policy])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{policy}");
        assert_eq!(output.stdout, b"", "{policy}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!("carve[usage]: option urlPolicy: {message}\n"),
            "{policy}"
        );
    }
}
