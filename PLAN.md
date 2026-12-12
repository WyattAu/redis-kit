# PLAN: redis-kit ledger

| ID | Milestone | Status | Evidence |
|---|---|---|---|
| R0 | RESP2 codec + connection + helpers | done | v0.1.0: golden vectors, incremental parse, live Docker roundtrip |
| R1 | Connection pool (deadpool-redis alternative) | done | cap, LIFO reuse, condvar waiters, shutdown, factory-failure slot recovery; 4 tests |
| R2 | Pub/sub (subscribe loop) | todo | RESP2 push messages already parse as arrays |
| R3 | Async transport (exec-driver) + wasm transport | todo | the `Transport` edge is the only change |
| R4 | Publish gates | todo | after a consumer pins it |

## Resume block

Next action: R1 pool, or R3 when a wasm consumer appears.
