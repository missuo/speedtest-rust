use crate::config::{self, Config, USER_AGENT};
use crate::render::Renderer;
use reqwest::Client;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    Download,
    Upload,
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Direction::Download => write!(f, "Download"),
            Direction::Upload => write!(f, "Upload"),
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TransferResult {
    pub direction: Direction,
    pub threads: usize,
    pub total_bytes: i64,
    pub duration: Duration,
    pub mbps: f64,
    pub fault_count: usize,
    pub had_fault: bool,
}

pub async fn run(
    client: &Client,
    cfg: &Config,
    dir: Direction,
    threads: usize,
    url: &str,
    renderer: &Arc<Renderer>,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> TransferResult {
    let max_bytes = cfg.max_bytes;
    let timeout = Duration::from_secs(cfg.timeout);

    let total_bytes = Arc::new(AtomicI64::new(0));
    let fault_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let start = Instant::now();

    // Progress reporter
    let total_clone = total_bytes.clone();
    let dir_label = dir.to_string();
    let renderer_clone = renderer.clone();
    let cancel_clone = cancel.clone();
    let progress_handle = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            if *cancel_clone.borrow() {
                return;
            }
            let cur = total_clone.load(Ordering::Relaxed);
            let elapsed = start.elapsed().as_secs_f64();
            if elapsed > 0.0 {
                let mbps = cur as f64 * 8.0 / (elapsed * 1_000_000.0);
                renderer_clone.progress(
                    &dir_label,
                    &format!(
                        "{:.1} Mbps  {}  {:.1}s",
                        mbps,
                        config::human_bytes(cur),
                        elapsed
                    ),
                );
            }
        }
    });

    // Monitor cancel signal and propagate to AtomicBool for upload streams
    let cancelled_clone = cancelled.clone();
    let mut cancel_watch = cancel.clone();
    let cancel_monitor = tokio::spawn(async move {
        let _ = cancel_watch.changed().await;
        cancelled_clone.store(true, std::sync::atomic::Ordering::Relaxed);
    });

    // Spawn transfer threads
    let mut handles = Vec::with_capacity(threads);
    for _ in 0..threads {
        let client = client.clone();
        let url = url.to_string();
        let total = total_bytes.clone();
        let faults = fault_count.clone();
        let cancel = cancel.clone();
        let cancelled = cancelled.clone();

        handles.push(tokio::spawn(async move {
            let fault = if dir == Direction::Download {
                do_download(&client, &url, max_bytes, timeout, &total, &cancel).await
            } else {
                do_upload(&client, &url, max_bytes, timeout, &total, &cancelled).await
            };
            if fault {
                faults.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    progress_handle.abort();
    cancel_monitor.abort();

    let dur = start.elapsed();
    let total = total_bytes.load(Ordering::Relaxed);
    let secs = dur.as_secs_f64().max(0.001);
    let mbps = total as f64 * 8.0 / (secs * 1_000_000.0);
    let fc = fault_count.load(Ordering::Relaxed);

    TransferResult {
        direction: dir,
        threads,
        total_bytes: total,
        duration: dur,
        mbps,
        fault_count: fc,
        had_fault: fc > 0,
    }
}

async fn do_download(
    client: &Client,
    url: &str,
    max_bytes: i64,
    timeout: Duration,
    shared: &Arc<AtomicI64>,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> bool {
    let resp = client
        .get(url)
        .timeout(timeout)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN,zh-Hans;q=0.9")
        .header("Accept-Encoding", "identity")
        .send()
        .await;

    match resp {
        Ok(mut r) => {
            if r.status().as_u16() >= 400 {
                return true;
            }
            let mut total: i64 = 0;
            let mut fault = false;
            loop {
                if *cancel.borrow() {
                    break;
                }
                match r.chunk().await {
                    Ok(Some(chunk)) => {
                        let n = chunk.len() as i64;
                        total += n;
                        shared.fetch_add(n, Ordering::Relaxed);
                        if total >= max_bytes {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        // Hitting the time limit is the normal way a round ends
                        fault = !e.is_timeout() || total == 0;
                        break;
                    }
                }
            }
            fault
        }
        Err(_) => true,
    }
}

async fn do_upload(
    client: &Client,
    url: &str,
    max_bytes: i64,
    timeout: Duration,
    shared: &Arc<AtomicI64>,
    cancelled: &Arc<std::sync::atomic::AtomicBool>,
) -> bool {
    // Create a stream of zero bytes, tracking local thread bytes for rollback
    let local_sent = Arc::new(AtomicI64::new(0));
    let shared_clone = shared.clone();
    let local_sent_clone = local_sent.clone();
    let cancelled_clone = cancelled.clone();
    let max = max_bytes as usize;

    let zero_body = reqwest::Body::wrap_stream(async_stream::stream! {
        let chunk_size = 256 * 1024;
        let chunk = vec![0u8; chunk_size];
        let mut sent = 0usize;
        while sent < max {
            if cancelled_clone.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let n = std::cmp::min(chunk_size, max - sent);
            sent += n;
            shared_clone.fetch_add(n as i64, Ordering::Relaxed);
            local_sent_clone.fetch_add(n as i64, Ordering::Relaxed);
            yield Ok::<_, std::io::Error>(bytes::Bytes::copy_from_slice(&chunk[..n]));
        }
    });

    let resp = client
        .put(url)
        .timeout(timeout)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN,zh-Hans;q=0.9")
        .header("Accept-Encoding", "identity")
        .header("Upload-Draft-Interop-Version", "6")
        .header("Upload-Complete", "?1")
        .body(zero_body)
        .send()
        .await;

    match resp {
        Ok(r) => {
            if r.status().as_u16() >= 400 {
                // Rollback only this thread's contribution
                let sent = local_sent.load(Ordering::Relaxed);
                shared.fetch_sub(sent, Ordering::Relaxed);
                return true;
            }
            false
        }
        // Hitting the time limit is the normal way a round ends
        Err(e) => !e.is_timeout() || local_sent.load(Ordering::Relaxed) == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const LIMIT: Duration = Duration::from_millis(400);

    fn client() -> Client {
        crate::http::init_tls();
        crate::http::builder().no_proxy().build().unwrap()
    }

    /// Serve one connection: send `reply`, then keep reading until the client
    /// leaves, or close at once.
    async fn serve(reply: &'static [u8], close: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 64 * 1024];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(reply).await;
            while !close && matches!(sock.read(&mut buf).await, Ok(n) if n > 0) {}
        });
        url
    }

    async fn download(reply: &'static [u8], close: bool) -> (bool, i64) {
        let url = serve(reply, close).await;
        let total = Arc::new(AtomicI64::new(0));
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let fault = do_download(&client(), &url, 1 << 30, LIMIT, &total, &rx).await;
        (fault, total.load(Ordering::Relaxed))
    }

    const PARTIAL: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\nhello";

    #[tokio::test]
    async fn download_time_limit_is_not_a_fault() {
        assert_eq!(download(PARTIAL, false).await, (false, 5));
    }

    #[tokio::test]
    async fn download_dropped_connection_is_a_fault() {
        assert!(download(PARTIAL, true).await.0);
    }

    #[tokio::test]
    async fn download_without_response_is_a_fault() {
        assert_eq!(download(b"", false).await, (true, 0));
    }

    #[tokio::test]
    async fn upload_stops_at_time_limit_without_fault() {
        let url = serve(b"", false).await;
        let total = Arc::new(AtomicI64::new(0));
        let cancelled = Arc::new(AtomicBool::new(false));
        let start = Instant::now();
        let fault = do_upload(&client(), &url, 1 << 40, LIMIT, &total, &cancelled).await;
        assert!(!fault);
        assert!(total.load(Ordering::Relaxed) > 0);
        assert!(start.elapsed() < LIMIT + Duration::from_secs(1));
    }
}
