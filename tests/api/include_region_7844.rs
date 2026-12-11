//! carve#7844: `api::include_region` selects a region as `@region:name` does
//! (C2-N-037 to C2-N-043), with the result carve-js `includeRegion` returns.

use carve::api::{self, RegionError};

type Selected = Result<(String, usize, usize), RegionError>;

fn ok(text: &str, start: usize, end: usize) -> (String, usize, usize) {
    (text.to_owned(), start, end)
}

fn region(text: &str, name: &str, code: bool) -> Selected {
    api::include_region(text, name, &{
        let mut options = api::RegionOptions::default();
        options.code = code;
        options
    })
    .map(|r| (r.text, r.start, r.end))
}

#[test]
fn selects_text_and_lines() {
    let cases: &[(&str, &str, bool, Selected)] = &[
        (
            "a\n%% #region r\nb\n%% #endregion r\nc\n",
            "r",
            false,
            Ok(ok("b\n", 3, 3)),
        ),
        (
            "a\n%% #region r\nx\ny\n%% #endregion r\nb\n",
            "r",
            false,
            Ok(ok("x\ny\n", 3, 4)),
        ),
        (
            "%% #region r\n%% #endregion\n",
            "r",
            false,
            Ok(ok("", 2, 1)),
        ),
        (
            "%% #region o\n%% #region i\nx\n%% #endregion\n%% #endregion o\n",
            "o",
            false,
            Ok(ok("%% #region i\nx\n%% #endregion\n", 2, 4)),
        ),
        (
            "\u{FEFF}%% #region r\nx\n%% #endregion\n",
            "r",
            false,
            Ok(ok("x\n", 2, 2)),
        ),
        (
            "%% #region r\r\nx\r\n%% #endregion\r\n",
            "r",
            false,
            Ok(ok("x\r\n", 2, 2)),
        ),
        (
            "%% #region r\r\nx\r\n%% #endregion\r\n",
            "r",
            true,
            Ok(ok("x\n", 2, 2)),
        ),
        (
            "#region r\n  a\r\n\tb\rc\n#endregion",
            "r",
            true,
            Ok(ok("  a\n\tb\rc\n", 2, 3)),
        ),
        (
            "%% #region r\nx\n%% #endregion",
            "r",
            false,
            Ok(ok("x\n", 2, 2)),
        ),
        (
            "/* #region r */\nx\n/* #endregion */\n",
            "r",
            true,
            Ok(ok("x\n", 2, 2)),
        ),
    ];
    for (text, name, code, expected) in cases {
        assert_eq!(&region(text, name, *code), expected, "{text:?}");
    }
}

#[test]
fn refuses_with_the_carve_js_reason() {
    use RegionError::{Malformed, Missing};
    let cases: &[(&str, &str, bool, RegionError)] = &[
        ("// #region r\nx\n// #endregion\n", "r", false, Missing),
        ("%% #region r\nx\n%% #endregion\n", "q", false, Missing),
        ("", "r", false, Missing),
        ("%% #region r\nx\n", "r", false, Malformed),
        ("%% #region r\nx\n%% #endregion q\n", "r", false, Malformed),
        (
            "%% #region r\n%% #endregion\n%% #region r\n%% #endregion\n",
            "r",
            false,
            Malformed,
        ),
        (
            "%% #region-r\n%% #region r\nx\n%% #endregion\n",
            "r",
            false,
            Malformed,
        ),
        ("/* #region r\nx\n/* #endregion */\n", "r", true, Malformed),
        ("%% #region r\nx\n%% #endregion\r", "r", false, Malformed),
    ];
    for (text, name, code, expected) in cases {
        assert_eq!(region(text, name, *code), Err(*expected), "{text:?}");
    }
    assert_eq!(Missing.reason(), "is not opened in the file");
    assert_eq!(
        Malformed.to_string(),
        "has a malformed or unmatched marker in the file"
    );
}
