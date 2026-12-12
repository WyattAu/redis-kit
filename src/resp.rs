//! RESP2 codec: command encoding and incremental reply parsing.
//!
//! Wire types (RESP2): simple string (`+`), error (`-`), integer (`:`),
//! bulk string (`$`), array (`*`). Parsing is incremental: a partial
//! buffer returns `Ok(None)` and the caller retries with more bytes.

/// One RESP2 value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RespValue {
    /// `+OK`
    Simple(String),
    /// `-ERR message`
    Error(String),
    /// `:42`
    Integer(i64),
    /// `$3\r\nfoo` (`None` is the null bulk string `$-1`).
    Bulk(Option<Vec<u8>>),
    /// `*2\r\n...` (`None` is the null array `*-1`).
    Array(Option<Vec<RespValue>>),
}

impl RespValue {
    /// Bulk payload as a string, when it is valid UTF-8.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Simple(s) => Some(s),
            Self::Bulk(Some(b)) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }

    /// The array items, if this is a non-null array.
    #[must_use]
    pub fn as_array(&self) -> Option<&[RespValue]> {
        match self {
            Self::Array(Some(items)) => Some(items),
            _ => None,
        }
    }
}

/// Why a reply could not be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RespError {
    /// Unknown type byte.
    UnknownType(u8),
    /// A line or length is not a valid number / UTF-8.
    Malformed,
    /// Declared length overflows.
    BadLength,
}

impl std::fmt::Display for RespError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownType(tag) => write!(f, "unknown RESP type byte {tag:?}"),
            Self::Malformed => f.write_str("malformed RESP"),
            Self::BadLength => f.write_str("RESP length invalid"),
        }
    }
}

impl std::error::Error for RespError {}

/// Encodes a command as `*N` of bulk strings (the universal RESP2 form
/// accepted by every Redis command).
#[must_use]
pub fn encode_command(args: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + args.iter().map(|a| a.len() + 16).sum::<usize>());
    out.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for arg in args {
        out.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        out.extend_from_slice(arg);
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Parses one reply from `buf`.
///
/// Returns `Ok(None)` when `buf` does not hold a full reply yet,
/// `Ok(Some((value, consumed)))` otherwise.
///
/// # Errors
/// Unknown type byte, malformed line, or invalid length.
pub fn parse_reply(buf: &[u8]) -> Result<Option<(RespValue, usize)>, RespError> {
    parse_at(buf, 0)
}

fn find_crlf(buf: &[u8], from: usize) -> Option<usize> {
    let rest = buf.get(from..)?;
    rest.windows(2).position(|w| w == b"\r\n").map(|p| from + p)
}

fn parse_at(buf: &[u8], pos: usize) -> Result<Option<(RespValue, usize)>, RespError> {
    let Some(&tag) = buf.get(pos) else {
        return Ok(None);
    };
    let Some(line_end) = find_crlf(buf, pos + 1) else {
        return Ok(None);
    };
    let line = buf.get(pos + 1..line_end).unwrap_or_default();
    let after = line_end + 2;
    match tag {
        b'+' => Ok(Some((RespValue::Simple(utf8(line)?), after))),
        b'-' => Ok(Some((RespValue::Error(utf8(line)?), after))),
        b':' => Ok(Some((RespValue::Integer(number(line)?), after))),
        b'$' => {
            let len = number(line)?;
            if len < 0 {
                return Ok(Some((RespValue::Bulk(None), after)));
            }
            let len = usize::try_from(len).map_err(|_| RespError::BadLength)?;
            let end = after.checked_add(len + 2).ok_or(RespError::BadLength)?;
            if buf.len() < end {
                return Ok(None);
            }
            let data = buf.get(after..after + len).ok_or(RespError::BadLength)?;
            // Trailing CRLF is consumed but not validated as content.
            Ok(Some((RespValue::Bulk(Some(data.to_vec())), end)))
        }
        b'*' => {
            let count = number(line)?;
            if count < 0 {
                return Ok(Some((RespValue::Array(None), after)));
            }
            let count = usize::try_from(count).map_err(|_| RespError::BadLength)?;
            let mut items = Vec::with_capacity(count.min(1024));
            let mut at = after;
            for _ in 0..count {
                match parse_at(buf, at)? {
                    Some((value, next)) => {
                        items.push(value);
                        at = next;
                    }
                    None => return Ok(None),
                }
            }
            Ok(Some((RespValue::Array(Some(items)), at)))
        }
        other => Err(RespError::UnknownType(other)),
    }
}

fn utf8(bytes: &[u8]) -> Result<String, RespError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| RespError::Malformed)
}

fn number(line: &[u8]) -> Result<i64, RespError> {
    std::str::from_utf8(line)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(RespError::Malformed)
}
