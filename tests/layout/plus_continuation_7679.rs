//! C2-L-025: a list item that holds a plus region reads its continuation
//! lines with the host prefix, with LF and CRLF line endings alike.
use carve::api;
use carve::options::ParseOptions;

fn item_style(source: &str) -> String {
    let result = api::parse_with_layout(source, &ParseOptions::default()).unwrap();
    result.layout.as_value()["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["path"] == "/children/0/children/0")
        .and_then(|node| node["continuationStyle"].as_str())
        .unwrap_or_default()
        .to_string()
}

#[test]
fn c2_l_025_plus_regions_keep_their_style_under_crlf() {
    for (lf, style) in [
        ("- +\ntext\n", "marker-line"),
        ("- a\n+\nText\n", "indent"),
        ("- +\n```\nx\n```\n", "indent"),
    ] {
        assert_eq!(item_style(lf), style, "{lf:?}");
        assert_eq!(
            item_style(&lf.replace('\n', "\r\n")),
            style,
            "{lf:?} with CRLF"
        );
    }
}
