use carve::api::json::call;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct WriteResponse {
    ok: Option<WriteOutput>,
}

#[derive(Deserialize)]
struct WriteOutput {
    output: String,
}

fn write(n: usize, text: &str) -> String {
    let mut children = Vec::new();
    for _ in 0..n {
        children.push(json!({"type":"span","children":[{"type":"text","value":"r"}]}));
        children.push(json!({"type":"text","value":text}));
    }
    let tree = json!({"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":children}]});
    let response: WriteResponse =
        serde_json::from_str(&call(&json!({"call":"write","tree":tree}).to_string()))
            .unwrap_or_else(|error| panic!("write response: {error}"));
    response.ok.unwrap_or_else(|| panic!("write failed")).output
}

#[test]
fn text_openers_before_spans_do_not_exhaust_the_cap() {
    let a = write(201, "{*x} ");
    assert!(
        a.ends_with("[r]{}\\{\\*x\\} [r]{}\\{\\*x\\}\n"),
        "{}",
        &a[a.len().saturating_sub(100)..]
    );
    let b = write(201, "*x ");
    assert!(
        b.ends_with("[r]{}\\*x [r]{}\\*x\n"),
        "{}",
        &b[b.len().saturating_sub(100)..]
    );
    let c = write(102, "{=x}{_y} ");
    assert!(
        c.ends_with("[r]{}\\{\\=x\\}\\{\\_y\\} [r]{}\\{\\=x\\}\\{\\_y\\}\n"),
        "{}",
        &c[c.len().saturating_sub(100)..]
    );
}

#[test]
fn bare_underscore_and_equals_do_not_consume_depth() {
    let output = write(201, "=x _y {*z} ");
    assert!(
        output.ends_with("[r]{}\\=x \\_y \\{\\*z\\} [r]{}\\=x \\_y \\{\\*z\\}\n"),
        "{}",
        &output[output.len().saturating_sub(100)..]
    );
    assert_eq!(output.matches("[r]{}").count(), 201);
}
