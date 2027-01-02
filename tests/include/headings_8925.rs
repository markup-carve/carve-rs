//! C2-X-077, C2-N-075: `carve.headingNumbers`, `carve.toc` and `carve.tocPlacement` read the headings of an expanded
//! include in its place (carve#8925, port of carve-js `test/include-top-level-headings-8925.test.ts`).

use crate::titles_8925::{Files, host, includes};
use carve::api::RenderOptions;
use carve::api::extensions::{self as ext, Bundle};

const FILES: Files = &[
    (
        "part",
        "== Part\n\n> == Quoted\n\n:::\n== In a div\n:::\n\n{{ deep }}\n",
    ),
    ("deep", "=== Deep\n"),
];
const SOURCE: &str =
    "::: toc\n:::\n\n= Top\n\n{{ part }}\n\n== Last\n\nSee </#Deep> and </#Last>.\n";

fn numbers() -> Bundle {
    ext::heading_numbers(ext::HeadingNumbersOptions::default())
}

fn toc() -> Bundle {
    ext::table_of_contents(ext::TableOfContentsOptions::default())
}

fn placement() -> Bundle {
    ext::toc_placement(ext::TocPlacementOptions::default())
}

fn html(source: &str, bundles: Vec<Bundle>, files: Files, sections: bool) -> String {
    let mut options = RenderOptions::default();
    options.includes = Some(includes(files));
    options.sections = sections;
    host(bundles)
        .render_with_diagnostics(source, &options)
        .unwrap()
        .html
}

fn between<'t>(text: &'t str, before: &str, after: &str) -> Vec<&'t str> {
    text.split(before)
        .skip(1)
        .filter_map(|rest| rest.split(after).next())
        .collect()
}

fn numbered(source: &str, files: Files) -> Vec<String> {
    between(
        &html(source, vec![numbers()], files, true),
        "section-number\">",
        "</h",
    )
    .iter()
    .map(|text| text.replace("</span>", ""))
    .collect()
}

fn entries(source: &str, bundle: Bundle, files: Files) -> Vec<String> {
    let html = html(source, vec![bundle], files, true);
    let nav = html.split("</nav>").next().unwrap_or_default();
    between(nav, "href=\"#", "\"")
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_number_and_an_entry_for_each_included_heading() {
    let files: Files = &[("part.crv", "== Included\n\nx\n")];
    let source = "= Book\n\n{{ part.crv }}\n\n== Next\n";
    assert_eq!(
        html(source, vec![numbers(), toc()], files, true),
        r##"<nav class="toc" aria-label="Table of contents">
  <ul>
    <li><a href="#Book">Book</a>
      <ul>
        <li><a href="#Included">Included</a></li>
        <li><a href="#Next">Next</a></li>
      </ul>
    </li>
  </ul>
</nav>
<section id="Book">
  <h1><span class="section-number">1</span> Book</h1>
  <section id="Included">
    <h2><span class="section-number">1.1</span> Included</h2>
    <p>x</p>
  </section>
  <section id="Next">
    <h2><span class="section-number">1.2</span> Next</h2>
  </section>
</section>"##
    );
}

#[test]
fn headings_stand_as_with_the_text_in_place() {
    let in_place = SOURCE
        .replace("{{ part }}\n", FILES[0].1)
        .replace("{{ deep }}\n", FILES[1].1);
    let mut from_two = ext::HeadingNumbersOptions::default();
    from_two.min_level = 2;
    let mut to_two = ext::TableOfContentsOptions::default();
    to_two.max_level = 2;
    for sections in [true, false] {
        let bundles: [fn() -> Bundle; 3] = [numbers, toc, placement];
        for bundle in bundles {
            assert_eq!(
                html(SOURCE, vec![bundle()], FILES, sections),
                html(&in_place, vec![bundle()], FILES, sections)
            );
        }
        for bundle in [
            ext::heading_numbers(from_two.clone()),
            ext::table_of_contents(to_two.clone()),
        ] {
            let host = host(vec![bundle]);
            let mut options = RenderOptions::default();
            options.includes = Some(includes(FILES));
            options.sections = sections;
            assert_eq!(
                host.render(SOURCE, &options).unwrap(),
                host.render(in_place.as_str(), &options).unwrap()
            );
        }
    }
    assert_eq!(
        numbered(SOURCE, FILES),
        ["1 Top", "1.1 Part", "1.1.1 Deep", "1.2 Last"]
    );
    assert!(html(SOURCE, vec![numbers()], FILES, true).contains(
        "See <a href=\"#Deep\">Section 1.1.1 - Deep</a> and <a href=\"#Last\">Section 1.2 - Last</a>."
    ));
    for bundle in [toc(), placement()] {
        assert_eq!(
            entries(SOURCE, bundle, FILES),
            ["Top", "Part", "Deep", "Last"]
        );
    }
}

#[test]
fn an_include_in_a_container_has_no_top_level_heading() {
    let source =
        "::: toc\n:::\n\n= Top\n\n> {{ deep }}\n\n- {{ deep }}\n\nx[^n]\n\n[^n]: {{ deep }}\n";
    assert_eq!(numbered(source, FILES), ["1 Top"]);
    for bundle in [toc(), placement()] {
        assert_eq!(entries(source, bundle, FILES), ["Top"]);
    }
}

#[test]
fn levels_count_after_a_shift_and_each_reach_of_a_file_counts() {
    let source = "::: toc\n:::\n\n= Top\n\n{{ deep @shift:-1 }}\n\n{{ deep }}\n";
    assert_eq!(numbered(source, FILES), ["1 Top", "1.1 Deep", "1.1.1 Deep"]);
    for bundle in [toc(), placement()] {
        assert_eq!(entries(source, bundle, FILES), ["Top", "Deep", "Deep-2"]);
    }
}

#[test]
fn an_unexpanded_include_and_an_unnumbered_heading_take_no_number() {
    let files: Files = &[("part", "{.unnumbered}\n== Part\n\n{{ gone }}\n\n=== Sub\n")];
    assert_eq!(
        numbered("= Top\n\n{{ part }}\n", files),
        ["1 Top", "1.1 Sub"]
    );
}

#[test]
fn an_included_file_can_place_the_table() {
    let files: Files = &[("part", "::: toc\n:::\n\n== Part\n")];
    assert_eq!(
        entries("= Top\n\n{{ part }}\n", placement(), files),
        ["Top", "Part"]
    );
}
