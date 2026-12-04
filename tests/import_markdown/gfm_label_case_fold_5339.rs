//! carve-rs#5339: GFM matches labels after a full Unicode case fold.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn capital_sharp_s_matches_ss() {
    assert_eq!(imported("[ẞ]\n\n[SS]: /url\n"), "[ẞ][SS]\n\n[SS]: /url\n");
    assert_eq!(
        imported("[x][ẞ] ![i][ẞ]\n\n[SS]: /url\n"),
        "[x][SS] ![i][SS]\n\n[SS]: /url\n"
    );
    assert_eq!(imported("[SS]\n\n[ẞ]: /url\n"), "[SS][ẞ]\n\n[ẞ]: /url\n");
    assert_eq!(
        imported("| a |\n|---|\n| [ẞ] x[^ẞ] |\n\n[SS]: /url\n\n[^ss]: n\n"),
        "|= a |\n| [ẞ][SS] x[^ss] |\n\n[^ss]: n\n\n[SS]: /url\n"
    );
}

#[test]
fn an_inline_destination_is_found_through_the_fold() {
    assert_eq!(imported("[ẞ]\n\n[SS]: <a b>\n"), "[ẞ][SS]\n\n[SS]: a%20b\n");
    assert_eq!(imported("[ẞ]\n\n[SS]: <>\n"), "[ẞ]()\n");
}

#[test]
fn the_first_definition_of_a_folded_label_counts() {
    assert_eq!(
        imported("[ẞ] [ß]\n\n[SS]: /url\n[ß]: /b\n[ẞ]: /c\n"),
        "[ẞ][SS] [ß][SS]\n\n[SS]: /url\n"
    );
}

#[test]
fn dotless_i_is_no_i() {
    assert_eq!(
        imported("[I] [ı]\n\n[ı]: /a\n[I]: /b\n"),
        "[I] [ı]\n\n[ı]: /a\n\n[I]: /b\n"
    );
}
