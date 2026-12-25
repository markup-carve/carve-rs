//! C2-H-163: a quote and a list item report each hidden block their profile refuses once.
use carve::api::json::call;

#[test]
fn each_hidden_block_is_reported_once() {
    for (source, count) in [
        ("> %%%\n> c\n> %%%\n>\n> q\n", 1),
        ("> q\n>\n> %%%\n> c\n> %%%\n", 1),
        ("> %%%\n> c\n> %%%\n>\n> q\n>\n> %%%\n> d\n> %%%\n", 2),
        ("- %%%\n  c\n  %%%\n\n  q\n", 1),
        ("> :::\n> :::\n", 1),
        ("> :::\n> :::\n>\n> q\n", 1),
        ("> :::\n> :::\n>\n> q\n>\n> r\n", 1),
        ("> %%%\n> c\n> %%%\n>\n> ```js\n> x\n> ```\n", 1),
    ] {
        let request = serde_json::json!({
            "call": "renderWithDiagnostics", "source": source, "options": {"profile": "comment"}
        });
        let out = call(&request.to_string());
        let found = out.matches("profile-construct-degraded").count();
        assert_eq!(found, count, "{out}");
    }
}
