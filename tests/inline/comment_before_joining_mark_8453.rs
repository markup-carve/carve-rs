//! A bare mark reads the character behind a braced comment for C2-I-050 as for every flank test (C2-I-026).
use carve::api::json::call;
use carve::options::RenderOptions;
use serde_json::{Value, json};

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

#[test]
fn a_joining_mark_behind_a_comment_makes_the_bare_mark_text() {
    for (mark, tag) in [('*', "strong"), ('/', "em")] {
        for joining in ['\u{301}', '\u{fe0f}', '\u{200d}'] {
            let cases = [
                ("mx{%%}j", "<p>mxj</p>"),
                ("mxm{%%}j", "<p>mxmj</p>"),
                ("m{%%}jxm", "<p>mjxm</p>"),
                ("mxm{%a%}{%b%}j", "<p>mxmj</p>"),
                ("mxm{% c %}j am", "<p><t>xmj a</t></p>"),
                ("{m{%%}jxm}", "<p><t>jx</t></p>"),
                ("mx{%%}jm", "<p><t>xj</t></p>"),
                ("mxm{%%}.", "<p><t>x</t>.</p>"),
            ];
            for (source, expected) in cases {
                let fill = |s: &str| {
                    s.replace('m', &mark.to_string())
                        .replace('j', &joining.to_string())
                };
                let expected = fill(expected).replace("<t>", &format!("<{tag}>"));
                let expected = expected.replace("</t>", &format!("</{tag}>"));
                assert_eq!(html(&fill(source)), expected, "{source} {mark} {joining:?}");
            }
        }
    }
}

#[test]
fn an_opener_that_starts_no_comment_is_read_as_text() {
    // C2-I-050: the `{%` before a joining mark opens no comment, so `{` is the next character.
    assert_eq!(
        html("*x*{%\u{301}%}\u{301}"),
        "<p><strong>x</strong>{%\u{301}%}\u{301}</p>"
    );
    assert_eq!(html("*x*{%\u{301}"), "<p><strong>x</strong>{%\u{301}</p>");
}

#[test]
fn the_writer_braces_a_pair_that_a_joining_mark_would_break() {
    for source in ["{*x*}{%%}\u{301}\n", "{/{%%}\u{301}x/}\n"] {
        let request = json!({"call": "format", "source": source}).to_string();
        let reply: Value = serde_json::from_str(&call(&request)).unwrap_or_default();
        assert_eq!(reply["ok"]["source"], source);
    }
}
