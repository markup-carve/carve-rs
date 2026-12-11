//! carve-rs#5755: a captioned block a profile refuses degrades as its figure
//! (C2-H-165), so its `profile-construct-degraded` loss names `figure`
//! (C2-H-129, C2-H-163), as carve-js does.

use carve::api::{self, Profile, RenderOptions};

fn messages(input: &str, profile: Profile) -> Vec<String> {
    let mut o = RenderOptions::default();
    o.profile = profile;
    let r = api::render_with_diagnostics(input, &o).unwrap();
    r.diagnostics
        .iter()
        .filter(|d| d.code == "profile-construct-degraded")
        .map(|d| d.message.clone())
        .collect()
}

const REFUSED: &str = "Degraded a construct the profile \"comment\" does not allow: figure.";

#[test]
fn a_captioned_display_math_paragraph_names_figure() {
    let got = messages("{#e1}\n$$`E=mc^2`\n^ Equation #: Mass\n", Profile::Comment);
    assert_eq!(got, [REFUSED]);
}

#[test]
fn a_captioned_code_block_names_figure() {
    let got = messages("{#c1}\n```\nx\n```\n^ Listing #: Code\n", Profile::Comment);
    assert_eq!(got, [REFUSED]);
}

#[test]
fn a_captioned_block_in_a_list_item_names_figure() {
    let got = messages("- ```\n  x\n  ```\n  ^ Listing #: Code\n", Profile::Comment);
    assert_eq!(got, [REFUSED]);
}

#[test]
fn a_captioned_block_inside_the_profile_is_not_reported() {
    assert!(messages("```\nx\n```\n^ Code\n", Profile::Article).is_empty());
}

#[test]
fn a_captioned_fence_an_extension_claims_keeps_block_extension() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "--profile", "comment", "--extensions"])
        .arg(r#"["carve.fencedRender.mermaid"]"#)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"```mermaid\nA-->B\n```\n^ cap\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("does not allow: block_extension."),
        "{stderr}"
    );
}
