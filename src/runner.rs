use crate::config::{self, Config};
use crate::endpoint::{self, Endpoint, IpInfo};
use crate::latency;
use crate::render::Renderer;
use crate::transfer::{self, Direction};
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;

/// Run the full speedtest pipeline.
/// Exit codes: 0 success, 2 degraded, 130 interrupted.
pub async fn run(
    cfg: &Config,
    renderer: &Arc<Renderer>,
    is_tty: bool,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> i32 {
    let mut degraded = false;

    renderer.line();
    renderer.banner("⚡ speedtest-rust");
    renderer.info(&format!("Config:  {}", cfg.summary()));
    renderer.line();

    renderer.header("Environment Check");
    renderer.info("Rust binary — no external dependencies required.");

    if *cancel.borrow() {
        renderer.warn("Interrupted.");
        return 130;
    }

    let cdn_host = endpoint::host_from_url(&cfg.dl_url);
    let ep = endpoint::choose(&cdn_host, renderer, is_tty, cancel).await;

    let mut client_builder = Client::builder()
        .timeout(Duration::from_secs(cfg.timeout + 5))
        .use_rustls_tls();

    if !ep.ip.is_empty() && !cdn_host.is_empty() {
        if let Ok(ip) = ep.ip.parse::<std::net::IpAddr>() {
            let socket_addr = std::net::SocketAddr::new(ip, 443);
            client_builder = client_builder.resolve(&cdn_host, socket_addr);
        }
    }

    let client = client_builder
        .build()
        .unwrap_or_else(|_| Client::new());

    if *cancel.borrow() {
        renderer.warn("Interrupted.");
        return 130;
    }

    if !gather_info(&cdn_host, &ep, renderer).await {
        degraded = true;
    }

    if *cancel.borrow() {
        renderer.warn("Interrupted.");
        return 130;
    }

    // Idle latency
    renderer.header("Idle Latency");
    renderer.info(&format!("Samples: {}", cfg.latency_count));

    let idle_stats =
        latency::measure_idle(&client, &cfg.latency_url, cfg.latency_count).await;
    renderer.result(&format!(
        "{:.2} ms median  (min {:.2} / avg {:.2} / max {:.2})  jitter {:.2} ms",
        idle_stats.median, idle_stats.min, idle_stats.avg, idle_stats.max, idle_stats.jitter
    ));

    let mut total_data: i64 = 0;

    // Collect results for summary
    struct RoundResult {
        label: String,
        mbps: f64,
        loaded_median: f64,
        loaded_jitter: f64,
    }
    let mut round_results: Vec<RoundResult> = Vec::new();

    // Test rounds
    struct Round<'a> {
        dir: Direction,
        threads: usize,
        label: &'a str,
        url: &'a str,
    }

    let rounds = vec![
        Round {
            dir: Direction::Download,
            threads: 1,
            label: "Download (single thread)",
            url: &cfg.dl_url,
        },
        Round {
            dir: Direction::Download,
            threads: cfg.threads,
            label: "Download (multi-thread)",
            url: &cfg.dl_url,
        },
        Round {
            dir: Direction::Upload,
            threads: 1,
            label: "Upload (single thread)",
            url: &cfg.ul_url,
        },
        Round {
            dir: Direction::Upload,
            threads: cfg.threads,
            label: "Upload (multi-thread)",
            url: &cfg.ul_url,
        },
    ];

    for round in &rounds {
        if *cancel.borrow() {
            break;
        }

        renderer.header(round.label);
        renderer.info(&format!("Threads: {}", round.threads));
        renderer.info(&format!("Limit: {} / {}s per thread", cfg.max, cfg.timeout));

        let loaded_probe =
            latency::LoadedProbe::start(client.clone(), cfg.latency_url.clone());
        let res =
            transfer::run(&client, cfg, round.dir, round.threads, round.url, renderer, cancel)
                .await;
        let loaded_stats = loaded_probe.stop().await;
        total_data += res.total_bytes;

        if round.threads <= 1 {
            renderer.result(&format!(
                "{:.0} Mbps  ({} in {:.1}s)",
                res.mbps,
                config::human_bytes(res.total_bytes),
                res.duration.as_secs_f64()
            ));
        } else {
            renderer.result(&format!(
                "{:.0} Mbps  ({} in {:.1}s, {} threads)",
                res.mbps,
                config::human_bytes(res.total_bytes),
                res.duration.as_secs_f64(),
                round.threads
            ));
        }

        if res.had_fault {
            renderer.warn(
                "Network issue detected during this round; result may be affected.",
            );
        }

        renderer.info(&format!(
            "Loaded latency: {:.2} ms  (jitter {:.2} ms)",
            loaded_stats.median, loaded_stats.jitter
        ));

        round_results.push(RoundResult {
            label: round.label.to_string(),
            mbps: res.mbps,
            loaded_median: loaded_stats.median,
            loaded_jitter: loaded_stats.jitter,
        });
    }

    if *cancel.borrow() {
        renderer.warn("Interrupted.");
        return 130;
    }

    // Summary
    renderer.line();
    renderer.banner("📊 Summary");
    renderer.line();

    // Server info
    let server_ip_display = if ep.ip.is_empty() { "?".to_string() } else { ep.ip.clone() };
    renderer.kv(
        "Server",
        &format!("{}  →  {}", cdn_host, server_ip_display),
    );
    if !ep.desc.is_empty() {
        renderer.kv("  Endpoint", &ep.desc);
    }

    renderer.kv(
        "Idle Latency",
        &format!(
            "{:.2} ms  (jitter {:.2} ms)",
            idle_stats.median, idle_stats.jitter
        ),
    );

    for rr in &round_results {
        renderer.kv(
            &rr.label,
            &format!(
                "{:.0} Mbps  (loaded {:.2} ms, jitter {:.2} ms)",
                rr.mbps, rr.loaded_median, rr.loaded_jitter
            ),
        );
    }

    renderer.kv(
        "Data Used",
        &config::human_bytes(total_data),
    );
    renderer.line();
    renderer.info("All tests complete.");
    renderer.line();

    if degraded {
        2
    } else {
        0
    }
}

async fn gather_info(host: &str, ep: &Endpoint, renderer: &Renderer) -> bool {
    let mut ok = true;
    renderer.header("Connection Information");

    let cinfo = endpoint::fetch_info("").await;
    let client_ip = if cinfo.query.is_empty() {
        ok = false;
        "?".to_string()
    } else {
        cinfo.query.clone()
    };
    let client_isp = if cinfo.isp.is_empty() {
        "?".to_string()
    } else {
        cinfo.isp.clone()
    };
    let client_as = if cinfo.as_field.is_empty() {
        "?".to_string()
    } else {
        cinfo.as_field.clone()
    };
    let client_loc = format_location(&cinfo);

    renderer.kv("Client", &format!("{}  ({})", client_ip, client_isp));
    renderer.kv("  ASN", &client_as);
    renderer.kv("  Location", &client_loc);

    let mut server_ip = ep.ip.clone();
    if server_ip.is_empty() && !host.is_empty() {
        server_ip = endpoint::resolve_host(host).await;
    }
    if server_ip.is_empty() {
        server_ip = "?".to_string();
        ok = false;
    }
    renderer.kv("Server", &format!("{}  →  {}", host, server_ip));
    if !ep.desc.is_empty() {
        renderer.kv("  Endpoint", &ep.desc);
    }

    if server_ip != "?" {
        let sinfo = endpoint::fetch_info(&server_ip).await;
        let s_as = if !sinfo.as_field.is_empty() {
            sinfo.as_field.clone()
        } else if !sinfo.org.is_empty() {
            sinfo.org.clone()
        } else {
            "?".to_string()
        };
        let s_loc = format_location(&sinfo);
        renderer.kv("  ASN", &s_as);
        renderer.kv("  Location", &s_loc);
    }

    ok
}

fn format_location(info: &IpInfo) -> String {
    let mut loc = info.city.clone();
    if !info.region_name.is_empty() && info.region_name != info.city {
        if !loc.is_empty() {
            loc.push_str(", ");
        }
        loc.push_str(&info.region_name);
    }
    if !info.country.is_empty() {
        if !loc.is_empty() {
            loc.push_str(", ");
        }
        loc.push_str(&info.country);
    }
    if loc.is_empty() {
        loc = "?".to_string();
    }
    loc
}
