use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use switchboard_core::budget::quota::{
    parse_retry_after, read_backoff, with_pool_quota, QuotaCallError, QUOTA_LOCK_WAIT,
};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::lock::run_tag;
use switchboard_core::CoreError;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-quota-int-{label}-{}", run_tag()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn send_stub_request(url: &str) -> Result<(), QuotaCallError> {
    let addr = url
        .strip_prefix("http://")
        .unwrap_or(url)
        .trim_end_matches('/');
    let mut stream = std::net::TcpStream::connect(addr)
        .map_err(|e| QuotaCallError::Other(CoreError::Io(e.to_string())))?;
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .map_err(|e| QuotaCallError::Other(CoreError::Io(e.to_string())))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| QuotaCallError::Other(CoreError::Io(e.to_string())))?;
    let status_line = raw.lines().next().unwrap_or_default();
    if status_line.contains(" 429 ") {
        let retry_after_secs = raw
            .lines()
            .find_map(|line| {
                line.len()
                    .checked_sub("retry-after:".len())
                    .filter(|_| line[.."retry-after:".len()].eq_ignore_ascii_case("retry-after:"))
                    .and_then(|_| parse_retry_after(line))
            })
            .unwrap_or(1);
        return Err(QuotaCallError::RateLimited {
            retry_after_secs,
            message: format!("rate limited for {retry_after_secs}s"),
        });
    }
    if status_line.contains(" 200 ") {
        return Ok(());
    }
    Err(QuotaCallError::Other(CoreError::Refused(format!(
        "unexpected response: {status_line}"
    ))))
}

#[test]
fn quota_child_worker_entrypoint() {
    if std::env::var("SB_QUOTA_CHILD_MODE").ok().as_deref() != Some("1") {
        return;
    }
    let dir = PathBuf::from(std::env::var("SB_QUOTA_DIR").expect("SB_QUOTA_DIR"));
    let url = std::env::var("SB_QUOTA_URL").expect("SB_QUOTA_URL");
    let pool = std::env::var("SB_QUOTA_POOL").expect("SB_QUOTA_POOL");
    let expect_429 = std::env::var("SB_QUOTA_EXPECT_429").ok().as_deref() == Some("1");

    let result = with_pool_quota(
        &dir,
        &pool,
        QUOTA_LOCK_WAIT,
        &SystemClock,
        &std::thread::sleep,
        || send_stub_request(&url),
    );
    if expect_429 {
        assert!(
            matches!(result, Err(CoreError::Refused(_))),
            "expected 429 refusal, got {result:?}"
        );
    } else {
        result.expect("child quota call should succeed");
    }
}

fn spawn_child(dir: &Path, url: &str, pool: &str, expect_429: bool) -> std::process::Child {
    let exe = std::env::current_exe().expect("current_exe");
    let mut cmd = Command::new(exe);
    cmd.args(["--exact", "quota_child_worker_entrypoint", "--nocapture"])
        .env("SB_QUOTA_CHILD_MODE", "1")
        .env("SB_QUOTA_DIR", dir)
        .env("SB_QUOTA_URL", url)
        .env("SB_QUOTA_POOL", pool);
    if expect_429 {
        cmd.env("SB_QUOTA_EXPECT_429", "1");
    }
    cmd.spawn().expect("spawn child test process")
}

#[test]
fn two_processes_on_one_pool_never_overlap_on_the_server() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{addr}");

    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_in_flight = Arc::new(AtomicUsize::new(0));
    let total = Arc::new(AtomicUsize::new(0));

    let server_in_flight = Arc::clone(&in_flight);
    let server_max = Arc::clone(&max_in_flight);
    let server_total = Arc::clone(&total);

    let server = std::thread::spawn(move || {
        let mut workers = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let in_flight = Arc::clone(&server_in_flight);
            let max_in_flight = Arc::clone(&server_max);
            let total = Arc::clone(&server_total);
            workers.push(std::thread::spawn(move || {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let active = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                server_fetch_max(&max_in_flight, active);
                total.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(120));
                in_flight.fetch_sub(1, Ordering::SeqCst);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }));
        }
        for w in workers {
            w.join().unwrap();
        }
    });

    let dir = temp_dir("overlap");
    let mut c1 = spawn_child(&dir, &url, "gemini", false);
    let mut c2 = spawn_child(&dir, &url, "gemini", false);
    let s1 = c1.wait().unwrap();
    let s2 = c2.wait().unwrap();
    server.join().unwrap();

    assert!(s1.success(), "child 1 failed: {s1}");
    assert!(s2.success(), "child 2 failed: {s2}");
    assert_eq!(total.load(Ordering::SeqCst), 2);
    assert_eq!(max_in_flight.load(Ordering::SeqCst), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

fn server_fetch_max(max: &AtomicUsize, val: usize) {
    let mut current = max.load(Ordering::SeqCst);
    while val > current {
        match max.compare_exchange_weak(current, val, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(next) => current = next,
        }
    }
}

#[test]
fn after_429_retry_after_second_process_waits_for_backoff_file() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{addr}");

    let sent_429 = Arc::new(AtomicBool::new(false));
    let second_received_at = Arc::new(AtomicI64::new(0));
    let server_sent_429 = Arc::clone(&sent_429);
    let server_second_at = Arc::clone(&second_received_at);

    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            if !server_sent_429.swap(true, Ordering::SeqCst) {
                let _ = stream.write_all(
                    b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 2\r\nContent-Length: 12\r\n\r\nrate limited",
                );
            } else {
                server_second_at.store(SystemClock.now(), Ordering::SeqCst);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        }
    });

    let dir = temp_dir("backoff");
    let s1 = spawn_child(&dir, &url, "gemini", true).wait().unwrap();
    assert!(s1.success(), "first child (expecting 429) failed: {s1}");

    let backoff = read_backoff(&dir, "gemini")
        .unwrap()
        .expect("backoff file should exist after 429");
    assert_eq!(backoff.retry_after_secs, 2);

    let started = Instant::now();
    let s2 = spawn_child(&dir, &url, "gemini", false).wait().unwrap();
    let elapsed = started.elapsed();
    server.join().unwrap();

    assert!(s2.success(), "second child failed: {s2}");
    let got_at = second_received_at.load(Ordering::SeqCst);
    assert!(
        got_at >= backoff.retry_at,
        "second request arrived at {got_at}, before retry_at {}",
        backoff.retry_at
    );
    assert!(
        elapsed >= Duration::from_millis(900),
        "expected wait for Retry-After backoff, elapsed={elapsed:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
