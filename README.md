# redis-kit

Estate Redis client core: a dependency-free RESP2 codec and a connection
layer over any transport.

Position: not a `redis`/`deadpool-redis` replacement (their gravity is the
full command surface and clustering); this is the estate's own protocol
core, shaped like sql-kit: codec here, pool next, transport anywhere
(TCP natively, WASI socket or JS bridge on wasm).

## What it does

| Module | Responsibility |
|---|---|
| `resp` | RESP2 codec: command encoding as bulk arrays; incremental reply parsing (simple/error/integer/bulk/array, nested, null forms). Partial input returns `Ok(None)`. |
| `conn` | `Connection<T: Transport>`: command roundtrip with an internal buffer, typed server errors, and helpers (`ping`, `get`, `set`, `del`, `incr`). `Transport` is implemented for `TcpStream`. |

## Testing

- Codec: golden vectors + incremental cuts (`tests/resp.rs`).
- Live: `tests/redis_roundtrip.rs` starts `redis:7-alpine` in Docker
  (self-skipping without Docker/image) and exercises SET/GET/INCR/DEL.
