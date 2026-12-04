use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options, render};

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn pointy_control_url_imports_as_a_bare_link() {
    let output = gfm("<http://\u{7}>");
    assert_eq!(output, "<[http://\u{7}>](http://%07>)\n");
    assert!(
        render(&output, &Options::default())
            .unwrap()
            .contains("href=\"http://%07&gt;\"")
    );
}

#[test]
fn seven_controls_four_schemes_four_tails_five_contexts() {
    let mut checked = 0;
    for code in [1, 2, 3, 7, 8, 14, 31] {
        for scheme in ["http", "https", "HTTP", "HTTPS"] {
            for tail in [">", ">x", ">tail", ">1"] {
                for context in 0..5 {
                    let url = format!("{scheme}://{}{tail}", char::from(code));
                    let input = match context {
                        0 => format!("<{url}"),
                        1 => url.clone(),
                        2 => format!("> <{url}"),
                        3 => format!("- <{url}"),
                        _ => format!("before <{url} after"),
                    };
                    let encoded = format!("{scheme}://%{code:02X}{tail}");
                    assert!(
                        gfm(&input).contains(&format!("[{url}]({encoded})")),
                        "{input:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 560);
}

#[test]
fn links_in_containers_but_not_code() {
    let url = "http://\u{7}>";
    let linked = "[http://\u{7}>](http://%07>)";
    assert_eq!(gfm(&format!("`<{url}`")), format!("`<{url}`\n"));
    assert_eq!(gfm(&format!("*<{url}*")), format!("/<{linked}/\n"));
    assert!(gfm(&format!("> - <{url}")).contains(linked));
    assert_eq!(
        gfm(&format!("before <{url} after")),
        format!("before <{linked} after\n")
    );
    assert_eq!(gfm("http://a\u{7}b"), "[http://a\u{7}b](http://a%07b)\n");
}

#[test]
fn delimiters_inside_control_url_are_claimed_before_emphasis() {
    assert_eq!(
        gfm("http://\u{7}*foo*"),
        "[http://\u{7}*foo](http://%07*foo)*\n"
    );
    assert_eq!(
        gfm("http://\u{7}~~foo~~"),
        "[http://\u{7}~~foo](http://%07~~foo)~~\n"
    );
    assert_eq!(
        gfm("http://\u{7}**foo**"),
        "[http://\u{7}**foo](http://%07**foo)**\n"
    );
    assert_eq!(
        gfm("http://\u{7}foo*bar*"),
        "[http://\u{7}foo*bar](http://%07foo*bar)*\n"
    );
}

#[test]
fn links_stay_out_of_labels() {
    assert_eq!(gfm("[http://\u{7}](x)"), "[http://\u{7}](x)\n");
    assert_eq!(gfm("![http://\u{7}](x)"), "![http://\u{7}](x)\n");
    assert_eq!(gfm("\\[ http://\u{7}x"), "[ [http://\u{7}x](http://%07x)\n");
    assert_eq!(
        gfm("[foo *bar* http://\u{7}x]"),
        "[foo /bar/ http://\u{7}x]\n"
    );
    assert_eq!(gfm("[foo *http://\u{7}x*]"), "[foo /http://\u{7}x/]\n");
    assert_eq!(
        gfm("\\[foo *bar* http://\u{7}x"),
        "[foo /bar/ [http://\u{7}x](http://%07x)\n"
    );
}

#[test]
fn character_references_use_authored_url_edges() {
    assert_eq!(gfm("http://\u{7}&copy;"), "[http://\u{7}](http://%07)©\n");
    assert_eq!(
        gfm("http://\u{7}&copy; tail"),
        "[http://\u{7}](http://%07)© tail\n"
    );
    assert_eq!(
        gfm("http://\u{7}&amp; tail"),
        "[http://\u{7}](http://%07)& tail\n"
    );
    assert_eq!(
        gfm("http://\u{7}&copy;x"),
        "[http://\u{7}&copy;x](http://%07&copy;x)\n"
    );
    assert_eq!(
        gfm("http://\u{7}&copy;&copy; tail"),
        "[http://\u{7}](http://%07)©© tail\n"
    );
    assert_eq!(
        gfm("&NotEqualTilde; http://\u{7}foo"),
        "≂̸ [http://\u{7}foo](http://%07foo)\n"
    );
    assert_eq!(
        gfm("http://\u{7}&NotEqualTilde;"),
        "[http://\u{7}](http://%07)≂̸\n"
    );
    for entity in ["&#0;", "&#xD800;"] {
        assert_eq!(
            gfm(&format!("{entity} http://\u{7}foo")),
            "� [http://\u{7}foo](http://%07foo)\n"
        );
    }
    assert_eq!(gfm("http://\u{7}&x;"), "[http://\u{7}](http://%07)&x;\n");
    assert_eq!(
        gfm("http://\u{7}&foo1;"),
        "[http://\u{7}&foo1](http://%07&foo1);\n"
    );
    assert_eq!(gfm("http://\u{7}&;"), "[http://\u{7}&](http://%07&);\n");
    assert_eq!(
        gfm("http://\u{7}&#65;"),
        "[http://\u{7}&#65](http://%07&#65);\n"
    );
    assert_eq!(
        gfm("http://\u{7}&#x41;"),
        "[http://\u{7}&\\#x41](http://%07&#x41);\n"
    );
}

#[test]
fn terminal_isolate_stays_inside_the_url_as_in_js_main() {
    assert_eq!(
        gfm("http://\u{7}foo\u{2069}"),
        "[http://\u{7}foo\u{2069}](http://%07foo\u{2069})\n"
    );
}

#[test]
fn escaped_table_pipe_before_url_keeps_full_link() {
    let input = "| a | b |\n|---|---|\n| x\\|y http://\u{7}z | q |\n";
    assert_eq!(
        gfm(input),
        "|= a |= b |\n| x\\|y [http://\u{7}z](http://%07z) | q |\n"
    );
    let input = "| a | b |\n|---|---|\n| x\\|y <http://\u{7}> | q |\n";
    assert_eq!(
        gfm(input),
        "|= a |= b |\n| x\\|y <[http://\u{7}>](http://%07>) | q |\n"
    );
}

#[test]
fn escaped_host_character_stays_text_when_control_starts_host() {
    assert_eq!(gfm("http://\u{7}\\.example"), "http://\u{7}.example\n");
    for count in 2..=5 {
        let input = format!("http://\u{7}{}.example", "\\".repeat(count));
        let expected = format!("http://\u{7}{}.example\n", "\\".repeat(count / 2 * 2));
        assert_eq!(gfm(&input), expected, "{input:?}");
    }
    assert_eq!(gfm("<http://\u{7}\\.example>"), "<http://\u{7}.example>\n");
    assert_eq!(
        gfm("[x](http://\u{7}\\.example)"),
        "\\[x](http://\u{7}.example)\n"
    );
    assert_eq!(
        gfm("http://a\u{7}\\.example"),
        "[http://a\u{7}\\\\.example](http://a%07\\.example)\n"
    );
}

#[test]
fn host_underscore_validation_matches_gfm() {
    for input in [
        "http://\u{7}_foo",
        "http://\u{7}_a.b",
        "http://\u{7}-foo_foo",
    ] {
        assert_eq!(gfm(input), format!("{input}\n"));
    }
    assert_eq!(
        gfm("http://\u{7}_a.b.c/x"),
        "[http://\u{7}_a.b.c/x](http://%07_a.b.c/x)\n"
    );
    assert_eq!(gfm("http://\u{7}\\._a"), "http://\u{7}._a\n");
    for mark in ['$', '+', '='] {
        let input = format!("http://\u{7}{mark}foo_foo");
        assert_eq!(gfm(&input), format!("[{input}](http://%07{mark}foo_foo)\n"));
    }
}
