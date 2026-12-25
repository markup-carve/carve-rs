use carve::api::{self, AlignmentClasses, HtmlImportOptions};
use serde_json::{Value, json};

fn imported(html: &str, classes: &Value) -> Value {
    let request = json!({"call":"importDocument","from":"html","source":html,"options":{"alignmentClasses":classes}});
    serde_json::from_str(&api::json::call(&request.to_string())).expect("JSON response")
}

#[test]
fn alignment_classes_map_css_and_align() {
    let classes = json!({"left":"align-left","center":"align-center","right":"align-right"});
    let result = imported(
        "<p class='old' style='color:red; text-align:right'>x</p>",
        &classes,
    );
    assert_eq!(
        result["ok"]["source"], "{.old .align-right style=color:red}\nx\n",
        "{result}"
    );
    let result = imported("<h2 class='old' align='center'>x</h2>", &classes);
    assert_eq!(result["ok"]["source"], "{.old .align-center}\n== x\n");
}

#[test]
fn option_is_html_only_and_validated() {
    let invalid = imported("<p>x</p>", &json!({"right":"has space"}));
    assert_eq!(invalid["error"]["option"], "alignmentClasses");
    let req = json!({"call":"importDocument","from":"gfm","source":"x","options":{"alignmentClasses":{"right":"r"}}});
    let result: Value =
        serde_json::from_str(&api::json::call(&req.to_string())).expect("valid test value");
    assert_eq!(result["error"]["option"], "alignmentClasses");
}

#[test]
fn typed_option_maps_alignment() {
    let mut options = HtmlImportOptions::default();
    options.alignment_classes = AlignmentClasses {
        right: Some("align-right".into()),
        ..Default::default()
    };
    let result = api::import_document("<p style='text-align:right'>x</p>", &options)
        .expect("valid test value");
    assert_eq!(result.source, "{.align-right}\nx\n");
}

#[test]
fn css_importance_and_special_div_paths() {
    let classes = json!({"left":"note","center":"align-center","right":"align-right"});
    let result = imported(
        "<p style='text-align:right; color:red; text-align:left !important; text-align:center'>x</p>",
        &classes,
    );
    assert_eq!(result["ok"]["source"], "{.note style=color:red}\nx\n");
    let result = imported("<div style='text-align:left'>x</div>", &classes);
    assert_eq!(result["ok"]["tree"]["children"][0]["type"], "div");
    let result = imported(
        "<div class='line-block' data-carve-line-block style='text-align:center'><p>x</p></div>",
        &classes,
    );
    assert_eq!(result["ok"]["tree"]["children"][0]["type"], "line_block");
    assert_eq!(
        result["ok"]["tree"]["children"][0]["attrs"]["classes"][0],
        "align-center"
    );
}

#[test]
fn line_block_uses_div_alignment_rule() {
    let html =
        "<div class='line-block' data-carve-line-block style='text-align: left;'><p>x</p></div>";
    let default = json!({"call":"importDocument","from":"html","source":html});
    let response: Value =
        serde_json::from_str(&api::json::call(&default.to_string())).expect("valid test value");
    let empty_map = imported(html, &json!({}));
    assert_eq!(empty_map["ok"]["source"], response["ok"]["source"]);
    let unmapped = imported(html, &json!({"right":"align-right"}));
    assert_eq!(unmapped["ok"]["source"], response["ok"]["source"]);
    assert!(
        response["ok"]["source"]
            .as_str()
            .expect("valid test value")
            .contains("align=left")
    );
}
