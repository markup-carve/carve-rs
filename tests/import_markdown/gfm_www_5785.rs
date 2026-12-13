//! The GFM www scanner follows micromark's case and literal boundaries.

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

#[test]
fn www_literals_match_the_reference() {
    let cases = [
        (
            "WWW.example.com",
            "[WWW.example.com](http://WWW.example.com)\n",
        ),
        ("a WWW.x/y_z", "a [WWW.x/y_z](http://WWW.x/y_z)\n"),
        ("www.\\@x.com", "[www.\\\\\\@x.com](http://www.\\@x.com)\n"),
        ("www.*a*", "[www.*a](http://www.*a)*\n"),
        ("www.&amp;.", "[www](http://www).&.\n"),
        ("www.a_", "[www.a](http://www.a)_\n"),
        ("_www.-_", "/[www.-](http://www.-)/\n"),
        ("www.foo *bar*", "[www.foo](http://www.foo) /bar/\n"),
        ("awww.foo *bar*", "awww.foo /bar/\n"),
        ("www.a_/path", "www.a_/path\n"),
        ("www.a_#x", "www.a_\\#x\n"),
        ("WWW.a.b_c", "WWW.a.b_c\n"),
        ("WWW.a._b", "WWW.a._b\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}
