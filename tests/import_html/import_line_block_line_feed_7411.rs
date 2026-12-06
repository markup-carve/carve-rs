//! carve#7411 and carve-rs#5320: the line feeds of an imported line-block stanza and the range of a text node that
//! ends in CRLF. Port of carve-js#6114; the expected sources and entries are the Expected sections of the tickets and
//! CC-2821 and CC-2822 of markup-carve/carve#7419.
use carve::api::{self, ImportOptions};

const OPEN: &str = "<div class=\"line-block\" data-carve-line-block=\"\">";

fn stanza(body: &str) -> String {
    format!("{OPEN}<p>{body}</p></div>")
}

#[test]
fn no_stanza_variant_is_refused() {
    let leads = ["", "\n", "  ", "\n  ", " \n", "\r\n"];
    let middles = ["z", "a b", "<em>z</em>", "&nbsp;&nbsp;z", "x\ny"];
    let seps = [
        "<br>", "<br>\n", "\n<br>", "<br>\n  ", " <br>", "\n", " \n ", "\n\n",
    ];
    let trails = ["", "\n", " \n", "<br>", "<br>\n", "<br> \n"];
    let mut count = 0;
    for lead in leads {
        for a in middles {
            for sep in seps {
                for b in middles {
                    for trail in trails {
                        let html = stanza(&format!("{lead}{a}{sep}{b}{trail}"));
                        let got =
                            api::import_document(&html, &ImportOptions::default()).expect("import");
                        assert!(
                            got.diagnostics
                                .iter()
                                .all(|e| e.code != "structure-unspellable"),
                            "{html:?}"
                        );
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 7200);
}
