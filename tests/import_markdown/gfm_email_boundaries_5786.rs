//! The GFM email scanner follows micromark's boundaries at references and escapes.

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
fn email_literals_follow_reference_and_escape_boundaries() {
    let cases = [
        (
            "&#x61;aBcx@q.r.st\\_",
            "a[aBcx@q.r.st](mailto:aBcx@q.r.st)_\n",
        ),
        ("- [\\+Bca@q.r.st", "- [[+Bca@q.r.st](mailto:+Bca@q.r.st)\n"),
        ("&#x61;a\\+@x.com", "a[a+\\@x.com](mailto:a+@x.com)\n"),
        ("a\\+b\\@c.d x@z.com", "a+b@c.d [x@z.com](mailto:x@z.com)\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}

#[test]
fn generated_email_boundaries_match_the_reference() {
    for i in 0..334 {
        let local = format!("a{i}Bcx");
        let domain = "q.r.st";
        let cases = [
            (
                format!("&#x61;{local}@{domain}\\_"),
                format!("a[{local}@{domain}](mailto:{local}@{domain})_\n"),
            ),
            (
                format!("- [\\+{local}@{domain}"),
                format!("- [[+{local}@{domain}](mailto:+{local}@{domain})\n"),
            ),
            (
                format!("&#x61;a{i}\\+@x.com"),
                format!("a[a{i}+\\@x.com](mailto:a{i}+@x.com)\n"),
            ),
        ];
        for (source, expected) in cases {
            assert_eq!(import(&source), expected, "{source:?}");
        }
    }
}

#[test]
fn neighboring_addresses_keep_their_own_boundaries() {
    let cases = [
        (
            "&#x61;a\\+b@c.d\\_x@z.com",
            "aa+b@[c.d_x@z.com](mailto:c.d_x@z.com)\n",
        ),
        (
            "&#x61;a\\+b@c.d\\+x@z.com",
            "a[a+b@c.d](mailto:a+b@c.d)+x@z.com\n",
        ),
        (
            "&#x61;a\\+b@c.d x@z.com",
            "a[a+b@c.d](mailto:a+b@c.d) [x@z.com](mailto:x@z.com)\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}
