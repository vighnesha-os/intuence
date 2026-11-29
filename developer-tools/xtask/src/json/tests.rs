use super::*;

#[test]
fn the_reader_reads_each_kind_of_value() {
    let value = Json::parse(
        r#" { "a" : [1, -2.5e+3, 0, true, false, null], "b": {"c": "d\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00"}, "e": [] , "f": {} } "#,
    )
    .unwrap();
    let a = value.get("a").and_then(Json::as_array).unwrap();
    assert_eq!(a.len(), 6);
    assert_eq!(a[0].as_u64(), Some(1));
    assert_eq!(a[1], Json::Number("-2.5e+3".into()));
    assert_eq!(a[1].as_u64(), None);
    assert_eq!(a[3].as_bool(), Some(true));
    assert_eq!(a[4].as_bool(), Some(false));
    assert_eq!(a[5], Json::Null);
    assert_eq!(
        value
            .get("b")
            .and_then(|b| b.get("c"))
            .and_then(Json::as_str),
        Some("d\"\\/\u{8}\u{c}\n\r\t\u{e9}\u{1F600}")
    );
    assert_eq!(value.get("e"), Some(&Json::Array(vec![])));
    assert_eq!(value.get("f"), Some(&Json::Object(vec![])));
    assert_eq!(value.get("missing"), None);
    assert_eq!(
        Json::parse("\"é, not escaped\"").unwrap().as_str(),
        Some("é, not escaped")
    );
}

#[test]
fn the_reader_refuses_what_is_not_json() {
    for bad in [
        "",
        "{",
        "{\"a\":1,}",
        "[1,]",
        "[1 2]",
        "{\"a\" 1}",
        "{a:1}",
        "\"no end",
        "\"a\u{1}b\"",
        "\"\\x\"",
        "\"\\u12\"",
        "\"\\u12g4\"",
        "\"\\ud83d\"",
        "\"\\ud83d\\u0041\"",
        "\"\\udc00\"",
        "01",
        "-",
        "1.",
        "1e",
        "+1",
        "tru",
        "nul",
        "{} {}",
        "[] x",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\"",
    ] {
        assert!(Json::parse(bad).is_err(), "accepted {bad:?}");
    }
    let deep = "[".repeat(DEPTH + 1) + &"]".repeat(DEPTH + 1);
    assert!(
        Json::parse(&deep).is_err(),
        "accepted nesting deeper than {DEPTH}"
    );
    let shallow = "[".repeat(DEPTH - 1) + &"]".repeat(DEPTH - 1);
    assert!(Json::parse(&shallow).is_ok());
}

#[test]
fn the_writer_writes_what_the_reader_reads_back() {
    let value = Json::Object(vec![
        (
            "title".into(),
            Json::String("TASKS 7: a \"quoted\" \\ title".into()),
        ),
        (
            "body".into(),
            Json::String("line one\nline two\r\n\ttabbed, é, \u{1F600}, \u{1}\u{1f}".into()),
        ),
        (
            "labels".into(),
            Json::Array(vec![Json::String("task".into())]),
        ),
        ("state".into(), Json::Null),
        ("locked".into(), Json::Bool(false)),
        ("number".into(), Json::Number("-12.5e+3".into())),
        ("empty".into(), Json::Object(vec![])),
    ]);
    let text = value.to_text();
    assert_eq!(Json::parse(&text), Ok(value));
    assert!(
        text.contains(r#""TASKS 7: a \"quoted\" \\ title""#),
        "{text}"
    );
    assert!(text.contains(r"line one\nline two\r\n\ttabbed"), "{text}");
    assert!(text.contains(r"\u0001\u001f"), "{text}");
    assert!(text.contains("é, \u{1F600}"), "{text}");
    assert!(!text.contains('\n'), "{text}");
}

#[test]
fn the_writer_writes_every_kind_of_value() {
    assert_eq!(Json::Null.to_text(), "null");
    assert_eq!(Json::Bool(true).to_text(), "true");
    assert_eq!(Json::Array(vec![]).to_text(), "[]");
    assert_eq!(
        Json::Array(vec![Json::Number("1".into()), Json::Number("2".into())]).to_text(),
        "[1,2]"
    );
    assert_eq!(
        Json::Object(vec![("a".into(), Json::String("b".into()))]).to_text(),
        r#"{"a":"b"}"#
    );
}
