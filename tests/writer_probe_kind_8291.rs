use carve::api::{Carve, FormatOptions};

#[test]
fn confirmed_probe_openers_supply_their_kind_to_the_whole_leaf() {
    let host = Carve::new();
    for mark in ['=', '~', '_'] {
        let input = format!("[{{{mark}^[{mark}}}\\]");
        let expected = format!("\\[{{{mark}^\\[{mark}}}]\n");
        let written = host
            .format(&input, &FormatOptions::default())
            .expect("format");
        assert_eq!(written, expected);
        assert_eq!(
            host.format(&written, &FormatOptions::default())
                .expect("reformat"),
            written
        );
    }
}
