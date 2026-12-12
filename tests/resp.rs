//! RESP2 codec golden vectors and incremental parsing.

use redis_kit::resp::{encode_command, parse_reply, RespValue};

#[test]
fn encodes_commands_as_bulk_arrays() {
    assert_eq!(
        encode_command(&[b"SET", b"k", b"v"]),
        b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$1\r\nv\r\n"
    );
    assert_eq!(encode_command(&[b"PING"]), b"*1\r\n$4\r\nPING\r\n");
    assert_eq!(
        encode_command(&[b"GET", b""]),
        b"*2\r\n$3\r\nGET\r\n$0\r\n\r\n"
    );
}

#[test]
fn parses_every_resp2_type() {
    let cases: &[(&[u8], RespValue)] = &[
        (b"+OK\r\n", RespValue::Simple("OK".into())),
        (b"-ERR boom\r\n", RespValue::Error("ERR boom".into())),
        (b":42\r\n", RespValue::Integer(42)),
        (b":-1\r\n", RespValue::Integer(-1)),
        (b"$3\r\nfoo\r\n", RespValue::Bulk(Some(b"foo".to_vec()))),
        (b"$0\r\n\r\n", RespValue::Bulk(Some(Vec::new()))),
        (b"$-1\r\n", RespValue::Bulk(None)),
        (b"*-1\r\n", RespValue::Array(None)),
    ];
    for (raw, expected) in cases {
        let (value, consumed) = parse_reply(raw).expect("parses").expect("complete");
        assert_eq!(&value, expected, "{raw:?}");
        assert_eq!(consumed, raw.len(), "{raw:?}");
    }
}

#[test]
fn parses_nested_arrays() {
    let raw = b"*2\r\n$3\r\nfoo\r\n*1\r\n:7\r\n";
    let (value, consumed) = parse_reply(raw).expect("parses").expect("complete");
    assert_eq!(consumed, raw.len());
    let items = value.as_array().expect("array");
    assert_eq!(items.first(), Some(&RespValue::Bulk(Some(b"foo".to_vec()))));
    let inner = items.get(1).and_then(RespValue::as_array).expect("nested");
    assert_eq!(inner.first(), Some(&RespValue::Integer(7)));
}

#[test]
fn incremental_parsing_returns_none_until_complete() {
    let raw = b"*2\r\n$3\r\nfoo\r\n:7\r\n";
    for cut in 0..raw.len() {
        assert_eq!(
            parse_reply(raw.get(..cut).expect("cut")),
            Ok(None),
            "cut at {cut}"
        );
    }
    assert!(parse_reply(raw).expect("parses").is_some());
}

#[test]
fn rejects_unknown_type_and_malformed() {
    use redis_kit::resp::RespError;
    assert_eq!(parse_reply(b"?what\r\n"), Err(RespError::UnknownType(b'?')));
    assert_eq!(parse_reply(b":notanumber\r\n"), Err(RespError::Malformed));
    assert_eq!(parse_reply(b"$x\r\n"), Err(RespError::Malformed));
}

#[test]
fn consumes_exactly_one_reply() {
    let raw = b"+OK\r\n+NEXT\r\n";
    let (first, consumed) = parse_reply(raw).expect("parses").expect("complete");
    assert_eq!(first, RespValue::Simple("OK".into()));
    let (second, _) = parse_reply(raw.get(consumed..).expect("rest"))
        .expect("parses")
        .expect("complete");
    assert_eq!(second, RespValue::Simple("NEXT".into()));
}
