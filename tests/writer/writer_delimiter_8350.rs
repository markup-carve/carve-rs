use carve::api::{Carve, FormatOptions};

#[test]
fn escape_the_text_mark_that_joins_the_closer() {
    let host = Carve::new();
    for input in [r"/{\//}/", r"*{\**}*!", r"> - /{\//}/ more"] {
        let expected = format!("{input}\n");
        assert_eq!(
            host.format(input, &FormatOptions::default())
                .expect("format"),
            expected
        );
    }
}

#[test]
fn braced_pairs_keep_the_brace_escape() {
    let host = Carve::new();
    for input in [r"{/ \{//}/}", r"{* \{**}*}"] {
        let expected = format!("{input}\n");
        assert_eq!(
            host.format(input, &FormatOptions::default())
                .expect("format"),
            expected
        );
    }
}
