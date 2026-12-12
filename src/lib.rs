//! # redis-kit
//!
//! The estate Redis client core: a dependency-free RESP2 codec and a
//! connection layer over any [`Transport`]. The transport is the edge:
//! a TCP stream natively, a WebSocket or WASI socket on wasm targets.
//!
//! Position: not a `redis`/`deadpool-redis` replacement (their gravity is
//! the full command surface + clustering); this is the estate's own
//! protocol core, shaped like sql-kit: codec here, pool next, transport
//! anywhere.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod conn;
pub mod pool;
pub mod resp;

pub use conn::{ConnError, Connection, Transport};
pub use pool::{Pool, PooledConnection};
pub use resp::{encode_command, parse_reply, RespError, RespValue};
