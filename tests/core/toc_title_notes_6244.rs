//! C2-A-025, C2-X-020: the title of a placed table of contents is visited before its body.
use carve::api::json::call;
use serde_json::{Value, json};

fn html(source: &str, extensions: &[&str]) -> String {
    let renderers: serde_json::Map<String, Value> = extensions
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let options = json!({"extensions": extensions, "renderers": renderers});
    let request = json!({"call": "render", "source": source, "options": options});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    answer["ok"]["html"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .to_string()
}

#[test]
fn a_note_in_the_title_is_numbered_before_one_in_the_body() {
    let out = html(
        "::: toc \"x^[n]\"\ny^[m]\n:::\n\n= A\n",
        &["carve.tocPlacement"],
    );
    let expected = r##"<p>y<a id="fnref2" href="#fn2" role="doc-noteref"><sup>2</sup></a></p>
<nav class="toc" aria-labelledby="toc-title-1">
  <p class="admonition-title" id="toc-title-1">x<a id="fnref1" href="#fn1" role="doc-noteref"><sup>1</sup></a></p>
  <ul>
    <li><a href="#A">A</a></li>
  </ul>
</nav>
"##;
    assert!(out.starts_with(expected), "{out}");
    assert!(out.find("<p>n<a") < out.find("<p>m<a"), "{out}");
}

#[test]
fn an_index_entry_in_the_title_is_counted_before_one_in_the_body() {
    let out = html(
        "::: toc \"x :index[a]\"\ny :index[a]\n:::\n\n= A\n",
        &["carve.tocPlacement", "carve.index"],
    );
    assert!(out.contains("<p>y <span id=\"idx-a-2\""), "{out}");
    assert!(out.contains(">x <span id=\"idx-a-1\""), "{out}");
}
