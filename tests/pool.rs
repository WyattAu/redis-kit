//! Pool semantics with a null transport: reuse, cap, shutdown.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use redis_kit::conn::{ConnError, Connection, Transport};
use redis_kit::pool::Pool;

struct NullTransport;

impl Transport for NullTransport {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }
    fn write_all(&mut self, _buf: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

fn factory(
    creates: &Arc<AtomicUsize>,
) -> impl FnMut() -> Result<Connection<NullTransport>, ConnError> {
    let c = Arc::clone(creates);
    move || {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Connection::new(NullTransport))
    }
}

#[test]
fn reuses_connections_lifo() {
    let pool: Pool<NullTransport> = Pool::new(2);
    let creates = Arc::new(AtomicUsize::new(0));

    let first = pool.acquire(factory(&creates)).expect("first");
    assert_eq!(pool.total(), 1);
    drop(first);
    let second = pool
        .acquire(|| -> Result<Connection<NullTransport>, ConnError> {
            Err(ConnError::Eof) // must never run: reuse only
        })
        .expect("reused");
    drop(second);
    assert_eq!(creates.load(Ordering::SeqCst), 1);
    assert_eq!(pool.total(), 1);
}

#[test]
fn blocks_at_cap_until_release() {
    let pool = Arc::new(Pool::<NullTransport>::new(1));
    let held = pool
        .acquire(|| Ok(Connection::new(NullTransport)))
        .expect("first");
    assert_eq!(pool.total(), 1);

    let p2 = Arc::clone(&pool);
    let waiter = std::thread::spawn(move || {
        let conn = p2
            .acquire(|| Err(ConnError::Eof)) // reuse only
            .expect("acquired after release");
        drop(conn);
    });
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(pool.total(), 1);
    drop(held);
    waiter.join().expect("waiter finished");
}

#[test]
fn shutdown_fails_waiters() {
    let pool: Pool<NullTransport> = Pool::new(1);
    pool.shutdown();
    let err = pool.acquire(|| Err(ConnError::Eof)).expect_err("shut down");
    assert!(matches!(err, ConnError::Eof));
}

#[test]
fn factory_failure_does_not_leak_the_slot() {
    let pool: Pool<NullTransport> = Pool::new(1);
    assert!(pool.acquire(|| Err(ConnError::Eof)).is_err());
    assert_eq!(pool.total(), 0);
    let conn = pool
        .acquire(|| Ok(Connection::new(NullTransport)))
        .expect("slot was freed");
    drop(conn);
}
