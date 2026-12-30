use crate::config::USER_AGENT;
use reqwest::Client;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct Stats {
    pub min: f64,
    pub avg: f64,
    pub median: f64,
    pub max: f64,
    pub jitter: f64,
    pub n: usize,
}

pub async fn measure_idle(
    client: &Client,
    url: &str,
    n: usize,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> Stats {
    // Discarded: opens the connection so samples exclude TCP/TLS setup
    let _ = probe(client, url).await;

    let mut samples = Vec::with_capacity(n);
    for _ in 0..n {
        if *cancel.borrow() {
            break;
        }
        let d = probe(client, url).await;
        if d >= 0.0 {
            samples.push(d);
        }
    }
    compute(&samples)
}

pub struct LoadedProbe {
    samples: std::sync::Arc<Mutex<Vec<f64>>>,
    cancel: tokio::sync::watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
}

impl LoadedProbe {
    pub fn start(client: Client, url: String) -> Self {
        let samples = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);

        let samples_clone = samples.clone();
        let handle = tokio::spawn(async move {
            // Discarded: may include TCP/TLS setup
            let _ = probe(&client, &url).await;
            loop {
                if *cancel_rx.borrow() {
                    return;
                }
                let d = probe(&client, &url).await;
                if d >= 0.0 {
                    samples_clone.lock().await.push(d);
                }
                if *cancel_rx.borrow() {
                    return;
                }
            }
        });

        Self {
            samples,
            cancel: cancel_tx,
            handle,
        }
    }

    pub async fn stop(self) -> Stats {
        let _ = self.cancel.send(true);
        let _ = self.handle.await;
        let s = self.samples.lock().await;
        compute(&s)
    }
}

async fn probe(client: &Client, url: &str) -> f64 {
    let start = Instant::now();
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(3))
        .header("User-Agent", USER_AGENT)
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN,zh-Hans;q=0.9")
        .header("Accept-Encoding", "identity")
        .send()
        .await;

    match resp {
        Ok(r) => {
            // Read full body
            let _ = r.bytes().await;
            start.elapsed().as_micros() as f64 / 1000.0
        }
        Err(_) => -1.0,
    }
}

pub fn compute(samples: &[f64]) -> Stats {
    let n = samples.len();
    if n == 0 {
        return Stats::default();
    }

    let mut sorted: Vec<f64> = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let sum: f64 = sorted.iter().sum();
    let avg = sum / n as f64;
    let min = sorted[0];
    let max = sorted[n - 1];

    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };

    // Mean difference between consecutive samples, in arrival order
    let jitter = if n > 1 {
        samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };

    Stats {
        min: (min * 100.0).round() / 100.0,
        avg: (avg * 100.0).round() / 100.0,
        median: (median * 100.0).round() / 100.0,
        max: (max * 100.0).round() / 100.0,
        jitter: (jitter * 100.0).round() / 100.0,
        n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_uses_arrival_order() {
        let s = compute(&[10.0, 20.0, 10.0, 20.0]);
        assert_eq!(s.jitter, 10.0);
        assert_eq!(s.median, 15.0);
        assert_eq!((s.min, s.max), (10.0, 20.0));
    }

    #[test]
    fn jitter_needs_two_samples() {
        assert_eq!(compute(&[]).jitter, 0.0);
        assert_eq!(compute(&[5.0]).jitter, 0.0);
    }
}
