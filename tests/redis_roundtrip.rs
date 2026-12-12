//! Live roundtrip against a real Redis server in Docker (self-skipping
//! when Docker or the image is unavailable).

use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;

use redis_kit::Connection;

struct Container(String);

impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.0]).output();
    }
}

fn docker_has_redis() -> bool {
    Command::new("docker")
        .args(["image", "inspect", "redis:7-alpine"])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

#[test]
fn redis_roundtrip_over_tcp() {
    if !docker_has_redis() {
        eprintln!("skipping: docker or redis:7-alpine unavailable");
        return;
    }
    let run = Command::new("docker")
        .args([
            "run",
            "-d",
            "--rm",
            "-p",
            "127.0.0.1::6379",
            "redis:7-alpine",
        ])
        .output()
        .expect("docker run");
    assert!(run.status.success(), "docker run failed");
    let id = String::from_utf8_lossy(&run.stdout).trim().to_string();
    let _container = Container(id.clone());

    let port_out = Command::new("docker")
        .args(["port", &id, "6379/tcp"])
        .output()
        .expect("docker port");
    let ports = String::from_utf8_lossy(&port_out.stdout).to_string();
    let addr = ports
        .lines()
        .next()
        .expect("a published port")
        .trim()
        .to_string();

    // The container may accept TCP before Redis answers: retry until a
    // real PING succeeds.
    let mut conn = None;
    for _ in 0..100 {
        if let Ok(stream) = TcpStream::connect(&addr) {
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("read timeout");
            let mut candidate = Connection::new(stream);
            if candidate.ping().is_ok() {
                conn = Some(candidate);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut conn = conn.expect("redis answering");

    conn.set("estate:test:key", b"value-123").expect("set");
    assert_eq!(
        conn.get("estate:test:key").expect("get"),
        Some(b"value-123".to_vec())
    );
    assert_eq!(conn.get("estate:test:missing").expect("get missing"), None);

    conn.set("estate:test:counter", b"0").expect("set counter");
    assert_eq!(conn.incr("estate:test:counter").expect("incr"), 1);
    assert_eq!(conn.incr("estate:test:counter").expect("incr"), 2);

    assert_eq!(conn.del("estate:test:key").expect("del"), 1);
    assert_eq!(conn.del("estate:test:key").expect("del again"), 0);
}
