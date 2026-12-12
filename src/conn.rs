//! Connection layer: commands over any [`Transport`], replies drained
//! from an internal buffer.

use std::io;

use crate::resp::{encode_command, parse_reply, RespError, RespValue};

/// Byte transport (blocking style). Native: [`std::net::TcpStream`].
/// wasm: whatever the platform provides (WASI socket, JS bridge).
pub trait Transport {
    /// Reads up to `buf.len()` bytes; `0` means EOF.
    ///
    /// # Errors
    /// Transport failure.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Writes all bytes.
    ///
    /// # Errors
    /// Transport failure.
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()>;
}

impl Transport for std::net::TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::io::Read::read(self, buf)
    }
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        std::io::Write::write_all(self, buf)
    }
}

/// Command failure.
#[derive(Debug)]
pub enum ConnError {
    /// Transport failure.
    Io(io::Error),
    /// Peer closed the connection.
    Eof,
    /// The server replied with an error (`-ERR ...`).
    Server(String),
    /// Malformed reply.
    Protocol(RespError),
}

impl std::fmt::Display for ConnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "transport: {e}"),
            Self::Eof => f.write_str("server closed the connection"),
            Self::Server(e) => write!(f, "server: {e}"),
            Self::Protocol(e) => write!(f, "protocol: {e}"),
        }
    }
}

impl std::error::Error for ConnError {}

impl From<io::Error> for ConnError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<RespError> for ConnError {
    fn from(e: RespError) -> Self {
        Self::Protocol(e)
    }
}

/// One Redis connection.
pub struct Connection<T: Transport> {
    transport: T,
    buf: Vec<u8>,
}

impl<T: Transport> std::fmt::Debug for Connection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("buffered", &self.buf.len())
            .finish()
    }
}

impl<T: Transport> Connection<T> {
    /// Wraps an established transport.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            buf: Vec::new(),
        }
    }

    /// Sends one command and returns its reply value.
    ///
    /// # Errors
    /// Transport failure, EOF, protocol error, or a server error reply.
    pub fn command(&mut self, args: &[&[u8]]) -> Result<RespValue, ConnError> {
        self.transport.write_all(&encode_command(args))?;
        loop {
            if let Some((value, used)) = parse_reply(&self.buf)? {
                self.buf.drain(..used);
                return match value {
                    RespValue::Error(e) => Err(ConnError::Server(e)),
                    other => Ok(other),
                };
            }
            let mut chunk = [0u8; 4096];
            let n = self.transport.read(&mut chunk)?;
            if n == 0 {
                return Err(ConnError::Eof);
            }
            self.buf
                .extend_from_slice(chunk.get(..n).unwrap_or_default());
        }
    }

    /// `PING` (expects `+PONG`).
    ///
    /// # Errors
    /// As [`Connection::command`].
    pub fn ping(&mut self) -> Result<(), ConnError> {
        let reply = self.command(&[b"PING"])?;
        if reply.as_str() == Some("PONG") {
            Ok(())
        } else {
            Err(ConnError::Server(format!(
                "unexpected PING reply: {reply:?}"
            )))
        }
    }

    /// `GET key`.
    ///
    /// # Errors
    /// As [`Connection::command`].
    pub fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, ConnError> {
        match self.command(&[b"GET", key.as_bytes()])? {
            RespValue::Bulk(v) => Ok(v),
            other => Err(ConnError::Server(format!(
                "unexpected GET reply: {other:?}"
            ))),
        }
    }

    /// `SET key value` (expects `+OK`).
    ///
    /// # Errors
    /// As [`Connection::command`].
    pub fn set(&mut self, key: &str, value: &[u8]) -> Result<(), ConnError> {
        let reply = self.command(&[b"SET", key.as_bytes(), value])?;
        if reply.as_str() == Some("OK") {
            Ok(())
        } else {
            Err(ConnError::Server(format!(
                "unexpected SET reply: {reply:?}"
            )))
        }
    }

    /// `DEL key`: number of keys removed.
    ///
    /// # Errors
    /// As [`Connection::command`].
    pub fn del(&mut self, key: &str) -> Result<i64, ConnError> {
        match self.command(&[b"DEL", key.as_bytes()])? {
            RespValue::Integer(n) => Ok(n),
            other => Err(ConnError::Server(format!(
                "unexpected DEL reply: {other:?}"
            ))),
        }
    }

    /// `INCR key`: the new value.
    ///
    /// # Errors
    /// As [`Connection::command`].
    pub fn incr(&mut self, key: &str) -> Result<i64, ConnError> {
        match self.command(&[b"INCR", key.as_bytes()])? {
            RespValue::Integer(n) => Ok(n),
            other => Err(ConnError::Server(format!(
                "unexpected INCR reply: {other:?}"
            ))),
        }
    }
}
