//! C2-H-165, C2-H-096: a cross-reference in degraded text writes its target's text (#5738).

use carve::api::{self, Options, Profile};

fn render(src: &str, profile: Profile) -> String {
    let mut opts = Options::default();
    opts.profile = profile;
    api::render(src, &opts).expect("renders")
}

const EQUATION: &str = "{#e1}\n$$`E=mc^2`\n^ Equation #: Mass\n";

#[test]
fn degraded_block_writes_the_target_text() {
    let src = format!(":: t\n: See </#e1> new\n\n{EQUATION}");
    assert_eq!(
        render(&src, Profile::Comment),
        "<p>t</p>\n<p>See Equation 1 new</p>\n<p>E=mc^2</p>\n<p>Equation 1: Mass</p>"
    );
}

#[test]
fn degraded_block_keeps_an_unresolved_reference_spelled() {
    assert_eq!(
        render(":: t\n: See </#zz> new\n", Profile::Comment),
        "<p>t</p>\n<p>See &lt;/#zz&gt; new</p>"
    );
}

#[test]
fn degraded_link_writes_the_target_text() {
    let src = format!("{EQUATION}\nSee [a </#e1>](https://x.org) z\n");
    assert_eq!(
        render(&src, Profile::Minimal),
        "<p>E=mc^2</p>\n<p>Equation 1: Mass</p>\n<p>See a Equation 1 z</p>"
    );
}
