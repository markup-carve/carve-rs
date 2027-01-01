use carve::api::{self, Carve, RenderOptions, extensions};
use std::fmt::Write as _;

fn html(source: &str, bundle: extensions::Bundle) -> String {
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    host.render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn hidden_heading_uses_keep_their_source_spelling_after_navigation_transforms() {
    let source = "= Foo\n\nSee [Foo][] [alias][Foo] [Foo] </#Foo>.\n";
    for extension in [
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        extensions::heading_permalinks(extensions::HeadingPermalinksOptions::default()),
    ] {
        let mut host = Carve::new();
        host.register(extension).unwrap();
        let mut options = RenderOptions::default();
        options.profile = carve::options::Profile::Comment;
        let out = host.render(source, &options).unwrap();
        assert!(
            out.contains("<p>See [Foo][] [alias][Foo] [Foo] &lt;/#Foo&gt;.</p>"),
            "{out}"
        );
    }
}

#[test]
fn external_links_cover_links_and_autolinks() {
    let out = html(
        "[a](https://x.org) <http://y.org> [b](/local)\n",
        extensions::external_links(extensions::ExternalLinksOptions::default()),
    );
    assert_eq!(
        out,
        "<p><a href=\"https://x.org\" rel=\"noopener noreferrer\" target=\"_blank\">a</a> <a href=\"http://y.org\" rel=\"noopener noreferrer\" target=\"_blank\">http://y.org</a> <a href=\"/local\">b</a></p>"
    );
}

#[test]
fn navigation_factories_preserve_heading_and_link_behavior() {
    // C2-H-208: the shift is the core option `headingShift`, not an extension.
    let opts = {
        let mut value = RenderOptions::default();
        value.heading_shift = 1;
        value
    };
    let shifted = Carve::new().render("= A\n", &opts).unwrap();
    assert!(shifted.contains("<h2>A</h2>"), "{shifted}");
    let permalink = html(
        "= A\n",
        extensions::heading_permalinks(extensions::HeadingPermalinksOptions::default()),
    );
    assert!(
        permalink.contains(
            "<h1>A <a href=\"#A\" class=\"permalink\" aria-label=\"Permalink\">¶</a></h1>"
        ),
        "{permalink}"
    );
    let numbered = html(
        "= A\n\n== B\n",
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
    );
    assert!(
        numbered.contains("<span class=\"section-number\">1.1</span> B"),
        "{numbered}"
    );
    let reference = html(
        "= A\n\n[A][]\n",
        extensions::heading_reference(extensions::HeadingReferenceOptions::default()),
    );
    assert!(reference.contains("class=\"heading-ref\""), "{reference}");
    let autolink = html(
        "Visit https://x.org/a. Mail a@b.co.\n",
        extensions::autolink(extensions::AutolinkOptions::default()),
    );
    assert!(
        autolink.contains("<a href=\"https://x.org/a\">https://x.org/a</a>"),
        "{autolink}"
    );
    assert!(
        autolink.contains("<a href=\"mailto:a@b.co\">a@b.co</a>"),
        "{autolink}"
    );
}

/// carve#8928: a scheme is compared without case and the destination stays as written.
#[test]
fn autolink_reads_the_mailto_scheme_in_any_case() {
    for address in ["MAILTO:a@b.co", "Mailto:a@b.co", "mailto:A@B.co"] {
        let linked = html(
            &format!("Mail {address}, or c@d.org.\n"),
            extensions::autolink(extensions::AutolinkOptions::default()),
        );
        let expected = format!(
            "<a href=\"{address}\">{address}</a>, or <a href=\"mailto:c@d.org\">c@d.org</a>."
        );
        assert!(linked.contains(&expected), "{linked}");
    }
}

#[test]
fn link_policy_filters_domains() {
    let options = {
        let mut value = extensions::LinkPolicyOptions::default();
        value.denied_domains = vec!["bad.org".into()];
        value.rel = vec!["nofollow".into()];
        value
    };
    let out = html(
        "[a](https://bad.org) [b](https://ok.org)\n",
        extensions::link_policy(options),
    );
    assert_eq!(
        out,
        "<p>a <a href=\"https://ok.org\" rel=\"nofollow\">b</a></p>"
    );
}

#[test]
fn external_links_are_available_at_the_json_boundary() {
    let request = serde_json::json!({"call":"render", "source":"[docs](https://example.com)", "options":{"extensions":["carve.externalLinks"]}});
    let response: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert_eq!(
        response["ok"]["html"],
        "<p><a href=\"https://example.com\" rel=\"noopener noreferrer\" target=\"_blank\">docs</a></p>"
    );
}

#[test]
fn external_links_keep_working_with_authored_and_generated_autolinks() {
    let request = serde_json::json!({"call":"render", "source":"[x](https://ext.org) and https://a.org and <http://b.org>\n", "options":{"extensions":["carve.autolink", "carve.externalLinks"]}});
    let response: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert!(response.get("error").is_none(), "{response}");
    let html = response["ok"]["html"].as_str().unwrap();
    for href in ["https://ext.org", "https://a.org", "http://b.org"] {
        assert!(
            html.contains(&format!(
                "href=\"{href}\" rel=\"noopener noreferrer\" target=\"_blank\""
            )),
            "{html}"
        );
    }
}

#[test]
fn table_of_contents_renders_and_falls_back() {
    let source = "= Intro\n\n== Usage\n\n=== Deep\n\n== Next\n";
    let out = html(
        source,
        extensions::table_of_contents(extensions::TableOfContentsOptions::default()),
    );
    assert!(
        out.starts_with("<nav class=\"toc\" aria-label=\"Table of contents\">"),
        "{out}"
    );
    assert!(out.contains("<li><a href=\"#Deep\">Deep</a></li>"), "{out}");
    let mut host = Carve::new();
    host.register(
        extensions::table_of_contents(extensions::TableOfContentsOptions::default())
            .without_renderers(),
    )
    .unwrap();
    let fallback = host.render(source, &RenderOptions::default()).unwrap();
    assert!(fallback.starts_with("<div class=\"toc\">"), "{fallback}");
    let mut host = Carve::new();
    host.register(extensions::heading_numbers(
        extensions::HeadingNumbersOptions::default(),
    ))
    .unwrap();
    host.register(extensions::table_of_contents(
        extensions::TableOfContentsOptions::default(),
    ))
    .unwrap();
    let with_numbers = host.render("= A\n", &RenderOptions::default()).unwrap();
    assert!(
        with_numbers.contains("<li><a href=\"#A\">A</a></li>"),
        "{with_numbers}"
    );
    assert!(
        !with_numbers.contains("<li><a href=\"#A\"><span class=\"section-number\""),
        "{with_numbers}"
    );
}

#[test]
fn toc_placement_claims_the_directive() {
    let out = html(
        "= A\n\n::: toc\n:::\n",
        extensions::toc_placement(extensions::TocPlacementOptions::default()),
    );
    assert!(out.contains("<nav class=\"toc\""), "{out}");
    assert!(out.contains("<li><a href=\"#A\">A</a></li>"), "{out}");
    let source = "= A\n\n== B\n\n{depth=1 .side}\n::: toc \"On this page\"\nIntro text.\n:::\n";
    let out = html(
        source,
        extensions::toc_placement(extensions::TocPlacementOptions::default()),
    );
    assert!(out.contains("class=\"toc side\""), "{out}");
    assert!(out.contains("aria-labelledby=\"toc-title-1\""), "{out}");
    assert!(
        out.contains("<p class=\"admonition-title\" id=\"toc-title-1\">On this page</p>"),
        "{out}"
    );
    assert!(out.contains("<li><a href=\"#A\">A</a></li>"), "{out}");
    assert!(!out.contains("href=\"#B\""), "{out}");
}

#[test]
fn autolink_matches_urls_and_email_without_nested_links() {
    let out = html(
        "Visit https://x.org/a. Mail a@b.co, or mailto:c@d.org!\n",
        extensions::autolink(extensions::AutolinkOptions::default()),
    );
    assert_eq!(
        out,
        "<p>Visit <a href=\"https://x.org/a\">https://x.org/a</a>. Mail <a href=\"mailto:a@b.co\">a@b.co</a>, or <a href=\"mailto:c@d.org\">mailto:c@d.org</a>!</p>"
    );
    let source = "`https://x.org` [https://y.org](/p) xhttps://z.org\n";
    assert_eq!(
        html(
            source,
            extensions::autolink(extensions::AutolinkOptions::default())
        ),
        api::render(source, &RenderOptions::default()).unwrap()
    );
}

#[test]
fn heading_reference_respects_definitions() {
    let out = html(
        "= Setup\n\n[Setup][] [here][Setup] [Doc][]\n\n[Doc]: https://x.org\n",
        extensions::heading_reference(extensions::HeadingReferenceOptions::default()),
    );
    assert!(
        out.contains("<a href=\"#Setup\" class=\"heading-ref\">Setup</a>"),
        "{out}"
    );
    assert!(out.contains("<a href=\"https://x.org\">Doc</a>"), "{out}");
    let mut host = Carve::new();
    host.register(extensions::heading_numbers(
        extensions::HeadingNumbersOptions::default(),
    ))
    .unwrap();
    host.register(extensions::heading_reference(
        extensions::HeadingReferenceOptions::default(),
    ))
    .unwrap();
    let out = host
        .render("= Setup\n\n[Setup][]\n", &RenderOptions::default())
        .unwrap();
    assert!(
        out.contains("<a href=\"#Setup\" class=\"heading-ref\">Setup</a>"),
        "{out}"
    );
}

#[test]
fn link_policy_filters_internal_and_numeric_hosts() {
    let options = {
        let mut value = extensions::LinkPolicyOptions::default();
        value.allow_internal = false;
        value
    };
    assert_eq!(
        html(
            "[x](doc/page) [y](a/b:c)\n",
            extensions::link_policy(options)
        ),
        "<p>x y</p>"
    );
    let options = {
        let mut value = extensions::LinkPolicyOptions::default();
        value.denied_domains = vec!["127.0.0.1".into()];
        value
    };
    assert_eq!(
        html(
            "[a](http://2130706433/) [b](http://0x7f.0.0.1/x) [c](https://ok.org)\n",
            extensions::link_policy(options)
        ),
        "<p>a b <a href=\"https://ok.org\">c</a></p>"
    );
}

#[test]
fn permalink_retains_explicit_mixed_case_id() {
    let options = {
        let mut value = extensions::HeadingPermalinksOptions::default();
        value.lowercase_ids = true;
        value
    };
    let out = html(
        "{#MiXeD}\n= Heading\n",
        extensions::heading_permalinks(options),
    );
    assert!(out.contains("id=\"MiXeD\""), "{out}");
    assert!(out.contains("href=\"#MiXeD\""), "{out}");
}

#[test]
fn link_policy_reads_bracketed_ipv6_host() {
    let options = {
        let mut value = extensions::LinkPolicyOptions::default();
        value.denied_domains = vec!["[::1]".into()];
        value
    };
    assert_eq!(
        html(
            "[local](http://[::1]/) [public](https://[2001:db8::1]/)\n",
            extensions::link_policy(options)
        ),
        "<p>local <a href=\"https://[2001:db8::1]/\">public</a></p>"
    );
}

#[test]
fn heading_number_xref_keeps_the_title_markup() {
    let out = html(
        "{#sub}\n== Sub *bold*\n\nSee </#sub>.\n",
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
    );
    assert!(
        out.contains(r##"<a href="#sub">Section 1 - Sub <strong>bold</strong></a>"##),
        "{out}"
    );
}

#[test]
fn heading_number_xref_to_a_linked_title_does_not_nest_links() {
    let out = html(
        "{#g}\n= See [guide](/guide) *now*\n\nGo to </#g>.\n",
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
    );
    assert!(
        out.contains(r##"<a href="#g">Section 1 - See guide <strong>now</strong></a>"##),
        "{out}"
    );
}

#[test]
fn toc_placement_lists_only_top_level_headings() {
    // carve#6531: the placed table lists the headings a section wraps, as tableOfContents does.
    let out = html(
        "= Top\n\n::: note\n= Inside\n:::\n\n::: toc\n:::\n",
        extensions::toc_placement(extensions::TocPlacementOptions::default()),
    );
    assert!(out.contains("<li><a href=\"#Top\">Top</a></li>"), "{out}");
    assert!(!out.contains("<a href=\"#Inside\">"), "{out}");
}

#[test]
fn heading_numbers_count_depth_not_level() {
    // carve#6531: a skipped level gives no duplicate number.
    let numbers = || extensions::heading_numbers(extensions::HeadingNumbersOptions::default());
    let skipped = html("= A\n\n=== C\n\n== B\n\n==== D\n", numbers());
    assert!(
        skipped.contains("<h3><span class=\"section-number\">1.1</span> C</h3>"),
        "{skipped}"
    );
    assert!(
        skipped.contains("<h2><span class=\"section-number\">1.2</span> B</h2>"),
        "{skipped}"
    );
    assert!(
        skipped.contains("<h4><span class=\"section-number\">1.2.1</span> D</h4>"),
        "{skipped}"
    );
    let leading = html("== B\n\n= A\n\n== C\n", numbers());
    assert!(
        leading.contains("<h2><span class=\"section-number\">1</span> B</h2>"),
        "{leading}"
    );
    assert!(
        leading.contains("<h1><span class=\"section-number\">2</span> A</h1>"),
        "{leading}"
    );
    assert!(
        leading.contains("<h2><span class=\"section-number\">2.1</span> C</h2>"),
        "{leading}"
    );
}

#[test]
fn heading_numbers_skip_headings_in_containers() {
    // carve#6531: headings in a note or list item get no number.
    let out = html(
        "= A\n\n::: note\n== N\n:::\n\n- item\n\n  == L\n\n== B\n",
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
    );
    assert!(out.contains("<h2 id=\"N\">N</h2>"), "{out}");
    assert!(out.contains("<h2 id=\"L\">L</h2>"), "{out}");
    assert!(
        out.contains("<h2><span class=\"section-number\">1.1</span> B</h2>"),
        "{out}"
    );
}

#[test]
fn table_of_contents_nests_by_depth_not_level() {
    // carve#6531, carve-rs#4701: a heading that closes deeper headings continues at its depth.
    let toc = || extensions::table_of_contents(extensions::TableOfContentsOptions::default());
    let nav = |out: &str| out[..out.find("</nav>").unwrap() + 6].to_owned();
    assert_eq!(
        nav(&html("= A\n\n=== C\n\n== B\n", toc())),
        "<nav class=\"toc\" aria-label=\"Table of contents\">\n  <ul>\n    <li><a href=\"#A\">A</a>\n      <ul>\n        <li><a href=\"#C\">C</a></li>\n        <li><a href=\"#B\">B</a></li>\n      </ul>\n    </li>\n  </ul>\n</nav>"
    );
    // A heading above the first one joins the outer list instead of being dropped.
    assert_eq!(
        nav(&html("=== C\n\n= A\n", toc())),
        "<nav class=\"toc\" aria-label=\"Table of contents\">\n  <ul>\n    <li><a href=\"#C\">C</a></li>\n    <li><a href=\"#A\">A</a></li>\n  </ul>\n</nav>"
    );
}

#[test]
fn heading_numbers_end_on_a_title_that_references_its_heading() {
    // The numbered link copies the title, which holds the same reference again.
    for source in [
        "{#a}\n= Ref </#a>\n",
        "{#a}\n= A </#b>\n\n{#b}\n= B </#a>\n",
    ] {
        let out = html(
            source,
            extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        );
        assert!(
            out.contains("<span class=\"section-number\">1</span>"),
            "{out}"
        );
    }
}

#[test]
fn toc_placement_with_heading_numbers_places_a_toc_in_a_toc_body() {
    let mut host = Carve::new();
    host.register(extensions::heading_numbers(
        extensions::HeadingNumbersOptions::default(),
    ))
    .unwrap();
    host.register(extensions::toc_placement(
        extensions::TocPlacementOptions::default(),
    ))
    .unwrap();
    let out = host
        .render(
            "{depth=1}\n::: toc \"Contents\"\n::: toc\n:::\n:::\n\n= A\n\n== B\n",
            &RenderOptions::default(),
        )
        .unwrap();
    assert_eq!(out.matches("<nav").count(), 2, "{out}");
    assert!(out.contains("1.1"), "{out}");
}

#[test]
fn heading_number_xref_in_a_title_copy_stays_a_reference() {
    // carve#6540 ruling A: in a copied title a reference links its heading with the plain title.
    let src = "{#a}\n= A </#b>\n\n{#b}\n= B </#c>\n\n{#c}\n= C *x*\n\nSee </#a>.\n";
    let numbers = |crossref| {
        extensions::heading_numbers({
            let mut value = extensions::HeadingNumbersOptions::default();
            value.crossref = crossref;
            value
        })
    };
    let out = html(src, numbers(extensions::CrossrefStyle::NumberTitle));
    assert!(
        out.contains(r##"<h1><span class="section-number">1</span> A <a href="#b">Section 2 - B C x</a></h1>"##),
        "{out}"
    );
    assert!(
        out.contains(r##"<p>See <a href="#a">Section 1 - A B </a>.</p>"##),
        "{out}"
    );
    let out = html(src, numbers(extensions::CrossrefStyle::Title));
    assert!(
        out.contains(r##"<p>See <a href="#a">A B </a>.</p>"##),
        "{out}"
    );
    let out = html(
        "{#a}\n= Ref </#a>\n\nSee </#a>.\n",
        numbers(extensions::CrossrefStyle::NumberTitle),
    );
    assert!(
        out.contains(r##"<h1><span class="section-number">1</span> Ref <a href="#a">Section 1 - Ref Ref </a></h1>"##),
        "{out}"
    );
}

#[test]
fn heading_number_xrefs_in_titles_grow_linearly() {
    // carve#6540: each title cites the next two headings; the copies grew 1.6x per heading.
    let size = |k: usize| {
        let mut source = String::new();
        for i in 0..k {
            writeln!(source, "{{#h{i}}}\n= T{i} </#h{}> </#h{}>\n", i + 1, i + 2).unwrap();
        }
        html(
            &source,
            extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        )
        .len()
    };
    let (small, large) = (size(20), size(80));
    assert!(large < small * 5, "{small} -> {large}");
}

#[test]
fn heading_number_copied_title_rows_of_the_spec() {
    // EXT-104 to EXT-106 of carve next2 5df1fb07 (carve#6554).
    let numbers = || extensions::heading_numbers(extensions::HeadingNumbersOptions::default());
    assert_eq!(
        html(
            "{#a}\n= A </#b>\n\n{#b}\n== B </#c>\n\n{#c}\n== C\n",
            numbers()
        ),
        "<section id=\"a\">\n  <h1><span class=\"section-number\">1</span> A <a href=\"#b\">Section 1.1 - B C</a></h1>\n  <section id=\"b\">\n    <h2><span class=\"section-number\">1.1</span> B <a href=\"#c\">Section 1.2 - C</a></h2>\n  </section>\n  <section id=\"c\">\n    <h2><span class=\"section-number\">1.2</span> C</h2>\n  </section>\n</section>"
    );
    let out = html(
        "{#h0}\n= T0 </#h1> </#h2>\n\n{#h1}\n= T1 </#h2> </#h3>\n\n{#h2}\n= T2 </#h3> </#h4>\n",
        numbers(),
    );
    assert!(
        out.contains(
            "<h1><span class=\"section-number\">1</span> T0 <a href=\"#h1\">Section 2 - T1 T2"
        ),
        "{out}"
    );
    let out = html("{#a}\n= Ref </#a>\n", numbers());
    assert!(
        out.contains(
            "<h1><span class=\"section-number\">1</span> Ref <a href=\"#a\">Section 1 - Ref Ref"
        ),
        "{out}"
    );
}

/// markup-carve/carve#7556: a definition key that differs only in case is another key (C2-I-079, C2-I-081).
#[test]
fn a_definition_in_another_case_leaves_heading_references() {
    let source = "= Foo\n\nSee [Foo][] and [foo][].\n\n[foo]: https://e.com\n";
    let linked = "<p>See <a href=\"#Foo\">Foo</a> and <a href=\"https://e.com\">foo</a>.</p>";
    for bundle in [
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        extensions::heading_permalinks(extensions::HeadingPermalinksOptions::default()),
    ] {
        let out = html(source, bundle);
        assert!(out.contains(linked), "{out}");
    }
    let out = html(
        source,
        extensions::heading_reference(extensions::HeadingReferenceOptions::default()),
    );
    assert!(
        out.contains("See <a href=\"#Foo\" class=\"heading-ref\">Foo</a> and"),
        "{out}"
    );
}

/// carve-rs#5408
#[test]
fn permalinks_keep_heading_references() {
    let out = html(
        "= Foo\n\n[Foo][] [x][Foo] </#Foo> [bar][]\n\n[bar]: #Foo\n",
        extensions::heading_permalinks(extensions::HeadingPermalinksOptions::default()),
    );
    assert!(
        out.contains(
            "<p><a href=\"#Foo\">Foo</a> <a href=\"#Foo\">x</a> <a href=\"#Foo\">Foo</a> <a href=\"#Foo\">bar</a></p>"
        ),
        "{out}"
    );
    let out = html(
        "= Foo\n\n[Foo][] </#Foo>\n",
        extensions::heading_permalinks({
            let mut value = extensions::HeadingPermalinksOptions::default();
            value.lowercase_ids = true;
            value
        }),
    );
    assert!(out.contains("<section id=\"foo\">"), "{out}");
    assert!(
        out.contains("<p><a href=\"#foo\">Foo</a> <a href=\"#foo\">Foo</a></p>"),
        "{out}"
    );
}

/// The heading extensions on `source`, whose includes read `files`: numbers, permalinks and references.
fn with_files(source: &str, files: &'static [(&'static str, &'static str)]) -> [String; 3] {
    let resolver = move |request: &carve::include::Request<'_>| {
        (files
            .iter()
            .find(|(name, _)| *name == request.path)
            .map(|(name, text)| (text.as_bytes().to_vec(), (*name).to_string()))
            .ok_or(carve::include::Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    };
    let options = {
        let mut value = RenderOptions::default();
        value.includes = Some(carve::include::Includes::new(std::sync::Arc::new(resolver)));
        value
    };
    [
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        extensions::heading_permalinks(extensions::HeadingPermalinksOptions::default()),
        extensions::heading_reference(extensions::HeadingReferenceOptions::default()),
    ]
    .map(|bundle| {
        let mut host = Carve::new();
        host.register(bundle).unwrap();
        host.render(source, &options).unwrap()
    })
}

/// markup-carve/carve#7571: a key is looked up in the file of the reference, then outward (C2-N-054).
#[test]
fn a_definition_counts_for_its_file_and_the_files_it_includes() {
    let outs = with_files(
        "= Foo\n\nSee [Foo][].\n\n{{ own }}\n\n{{ bare }}\n\n[Bar]: #bar\n",
        &[
            ("own", "In [Foo][].\n\n[Foo]: #own\n"),
            ("bare", "Out [Foo][] [Bar][].\n"),
        ],
    );
    for (out, class) in outs.iter().zip(["", "", " class=\"heading-ref\""]) {
        let link = format!("<a href=\"#Foo\"{class}>Foo</a>");
        for line in [
            format!("<p>See {link}.</p>"),
            "<p>In <a href=\"#own\">Foo</a>.</p>".to_string(),
            format!("<p>Out {link} <a href=\"#bar\">Bar</a>.</p>"),
        ] {
            assert!(out.contains(&line), "{line}\n{out}");
        }
    }
}

/// C2-N-092: a copy sees the definitions of the file its snippet stands in, before or behind the include.
#[test]
fn a_snippet_copy_is_read_in_the_file_of_its_snippet() {
    const FILES: &[(&str, &str)] = &[("a", "{$s}: In [x][Foo].\n\n[Foo]: #Foo\n")];
    for source in [
        "= Foo\n\n{{ a }}\n\n{{ $s }}\n\n[Foo][]\n",
        "= Foo\n\n{{ $s }}\n\n{{ a }}\n\n[Foo][]\n",
    ] {
        let [_, _, out] = with_files(source, FILES);
        assert!(out.contains("<p>In <a href=\"#Foo\">x</a>.</p>"), "{out}");
        assert!(
            out.contains("<p><a href=\"#Foo\" class=\"heading-ref\">Foo</a></p>"),
            "{out}"
        );
    }
}
