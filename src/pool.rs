//! Blocking connection pool: cap, LIFO reuse, condvar waiters, shutdown.
//! The `deadpool-redis` lane of redis-kit.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

use crate::conn::{ConnError, Connection, Transport};

struct PoolInner<T: Transport> {
    idle: VecDeque<Connection<T>>,
    total: usize,
    max: usize,
    closed: bool,
}

/// At most `max` live connections, reused LIFO, created through the
/// caller-supplied factory and parked on a condvar when the pool is full.
pub struct Pool<T: Transport> {
    inner: Arc<Mutex<PoolInner<T>>>,
    cvar: Arc<Condvar>,
}

impl<T: Transport + Send + 'static> Pool<T> {
    /// Creates a pool holding at most `max` connections.
    #[must_use]
    pub fn new(max: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(PoolInner {
                idle: VecDeque::new(),
                total: 0,
                max: max.max(1),
                closed: false,
            })),
            cvar: Arc::new(Condvar::new()),
        }
    }

    /// Gets an idle connection or creates one with `factory` (blocking
    /// while the pool is at its cap and every connection is checked
    /// out). The factory runs without the pool lock held.
    ///
    /// # Errors
    /// Factory failure, or the pool has been shut down.
    pub fn acquire(
        &self,
        mut factory: impl FnMut() -> Result<Connection<T>, ConnError>,
    ) -> Result<PooledConnection<T>, ConnError> {
        let mut inner = self.inner.lock().expect("pool mutex poisoned");
        loop {
            if inner.closed {
                return Err(ConnError::Eof);
            }
            if let Some(conn) = inner.idle.pop_back() {
                return Ok(PooledConnection {
                    conn: Some(conn),
                    inner: Arc::clone(&self.inner),
                    cvar: Arc::clone(&self.cvar),
                });
            }
            if inner.total < inner.max {
                inner.total += 1;
                drop(inner);
                return match factory() {
                    Ok(conn) => Ok(PooledConnection {
                        conn: Some(conn),
                        inner: Arc::clone(&self.inner),
                        cvar: Arc::clone(&self.cvar),
                    }),
                    Err(e) => {
                        let mut inner = self.inner.lock().expect("pool mutex poisoned");
                        inner.total -= 1;
                        self.cvar.notify_one();
                        Err(e)
                    }
                };
            }
            inner = self
                .cvar
                .wait(inner)
                .expect("pool mutex poisoned while waiting");
        }
    }

    /// Live connection count (idle + checked out).
    #[must_use]
    pub fn total(&self) -> usize {
        self.inner.lock().expect("pool mutex poisoned").total
    }

    /// Shuts the pool down: waiters fail, returned connections drop.
    pub fn shutdown(&self) {
        let mut inner = self.inner.lock().expect("pool mutex poisoned");
        inner.closed = true;
        inner.idle.clear();
        drop(inner);
        self.cvar.notify_all();
    }
}

/// A checked-out connection; returns to its pool on drop.
pub struct PooledConnection<T: Transport> {
    conn: Option<Connection<T>>,
    inner: Arc<Mutex<PoolInner<T>>>,
    cvar: Arc<Condvar>,
}

impl<T: Transport> std::fmt::Debug for PooledConnection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PooledConnection").field(&self.conn).finish()
    }
}

impl<T: Transport> std::ops::Deref for PooledConnection<T> {
    type Target = Connection<T>;
    fn deref(&self) -> &Connection<T> {
        self.conn.as_ref().expect("connection present outside Drop")
    }
}

impl<T: Transport> std::ops::DerefMut for PooledConnection<T> {
    fn deref_mut(&mut self) -> &mut Connection<T> {
        self.conn.as_mut().expect("connection present outside Drop")
    }
}

impl<T: Transport> Drop for PooledConnection<T> {
    fn drop(&mut self) {
        let Some(conn) = self.conn.take() else {
            return;
        };
        let mut inner = self.inner.lock().expect("pool mutex poisoned");
        if inner.closed {
            inner.total -= 1;
        } else {
            inner.idle.push_back(conn);
        }
        drop(inner);
        self.cvar.notify_one();
    }
}
