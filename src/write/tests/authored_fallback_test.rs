use super::*;

#[test]
fn format_plain_reads_its_body_for_the_authored_fallback() {
    let body = "[a *[a][]*[x]: /u\n".repeat(122);
    assert_eq!(format_plain(&body).as_deref(), Some(body.as_str()));
}
