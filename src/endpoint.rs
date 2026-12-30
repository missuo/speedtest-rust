use crate::http;
use crate::render::Renderer;
use regex::Regex;
use serde::Deserialize;
use std::io::{self, BufRead, Write};
use std::net::IpAddr;
use std::sync::LazyLock;
use std::time::Duration;

static IPV4_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").unwrap());

static IPV6_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:[0-9a-f]{0,4}:){2,7}[0-9a-f]{0,4}").unwrap());

const DOH_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub ip: String,
    pub desc: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct IpInfo {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub query: String,
    #[serde(rename = "as", default)]
    pub as_field: String,
    #[serde(default)]
    pub isp: String,
    #[serde(default)]
    pub org: String,
    #[serde(default)]
    pub city: String,
    #[serde(rename = "regionName", default)]
    pub region_name: String,
    #[serde(default)]
    pub country: String,
}

#[derive(Debug, Deserialize)]
struct DohAnswer {
    data: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DohResponse {
    #[serde(rename = "Answer", default)]
    answer: Vec<DohAnswer>,
}

struct DohResult {
    ips: Vec<String>,
    timed_out: bool,
}

pub async fn choose(
    host: &str,
    renderer: &Renderer,
    is_tty: bool,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> Endpoint {
    renderer.header("Endpoint Selection");

    if host.is_empty() {
        renderer.warn("Could not parse host from DL_URL. Skip endpoint selection.");
        return Endpoint {
            ip: String::new(),
            desc: String::new(),
        };
    }
    renderer.info(&format!("Host: {}", host));

    let cf_a_url = format!("https://cloudflare-dns.com/dns-query?name={}&type=A", host);
    let cf_aaaa_url = format!(
        "https://cloudflare-dns.com/dns-query?name={}&type=AAAA",
        host
    );
    let ali_a_url = format!(
        "https://dns.alidns.com/resolve?name={}&type=A&short=1",
        host
    );
    let ali_aaaa_url = format!(
        "https://dns.alidns.com/resolve?name={}&type=AAAA&short=1",
        host
    );

    let (cf_a, cf_aaaa, ali_a, ali_aaaa) = tokio::join!(
        query_cf_doh(host, &cf_a_url),
        query_cf_doh(host, &cf_aaaa_url),
        query_ali_doh(host, &ali_a_url),
        query_ali_doh(host, &ali_aaaa_url),
    );

    let ips = merge_ips4(&cf_a.ips, &cf_aaaa.ips, &ali_a.ips, &ali_aaaa.ips);

    if ips.is_empty() {
        let cf_timed_out = cf_a.timed_out && cf_aaaa.timed_out;
        let ali_timed_out = ali_a.timed_out && ali_aaaa.timed_out;
        if cf_timed_out && ali_timed_out {
            renderer.warn("Dual DoH (CF + Ali) both timed out. Fallback to system DNS.");
            if let Some(fb) = resolve_system(host).await {
                let ep = Endpoint {
                    ip: fb.clone(),
                    desc: "system DNS fallback".to_string(),
                };
                renderer.info(&format!("Selected endpoint: {} ({})", ep.ip, ep.desc));
                return ep;
            }
            renderer.warn("Could not resolve endpoint IP, continue with default DNS.");
            return Endpoint {
                ip: String::new(),
                desc: String::new(),
            };
        }
        renderer.warn("Dual DoH returned no IP endpoint, continue with default DNS.");
        return Endpoint {
            ip: String::new(),
            desc: String::new(),
        };
    }

    let mut endpoints = Vec::with_capacity(ips.len());
    for ip in &ips {
        let desc = fetch_ip_desc(ip).await;
        endpoints.push(Endpoint {
            ip: ip.clone(),
            desc,
        });
    }

    renderer.info("Available endpoints:");
    for (i, ep) in endpoints.iter().enumerate() {
        renderer.info(&format!("  {}) {}  {}", i + 1, ep.ip, ep.desc));
    }

    let mut choice = 0usize;
    if endpoints.len() > 1 && is_tty {
        choice = prompt_choice(endpoints.len(), renderer, cancel).await;
    }

    let selected = endpoints[choice].clone();
    renderer.info(&format!(
        "Selected endpoint: {} ({})",
        selected.ip, selected.desc
    ));
    selected
}

pub fn host_from_url(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
        .unwrap_or_default()
}

async fn query_cf_doh(_host: &str, url: &str) -> DohResult {
    let client = http::builder()
        .timeout(DOH_TIMEOUT)
        .build()
        .expect("failed to build HTTP client");
    let resp = client
        .get(url)
        .header("Accept", "application/dns-json")
        .send()
        .await;
    match resp {
        Ok(r) => {
            if let Ok(body) = r.bytes().await {
                let ips = extract_ips_from_body(&body);
                DohResult {
                    ips,
                    timed_out: false,
                }
            } else {
                DohResult {
                    ips: vec![],
                    timed_out: false,
                }
            }
        }
        Err(e) => DohResult {
            ips: vec![],
            timed_out: e.is_timeout(),
        },
    }
}

async fn query_ali_doh(_host: &str, url: &str) -> DohResult {
    let client = http::builder()
        .timeout(DOH_TIMEOUT)
        .build()
        .expect("failed to build HTTP client");
    let resp = client.get(url).send().await;
    match resp {
        Ok(r) => {
            if let Ok(body) = r.bytes().await {
                let ips = extract_ips_from_body(&body);
                DohResult {
                    ips,
                    timed_out: false,
                }
            } else {
                DohResult {
                    ips: vec![],
                    timed_out: false,
                }
            }
        }
        Err(e) => DohResult {
            ips: vec![],
            timed_out: e.is_timeout(),
        },
    }
}

fn extract_ips_from_body(body: &[u8]) -> Vec<String> {
    // Try JSON structured parsing first
    if let Ok(dr) = serde_json::from_slice::<DohResponse>(body)
        && !dr.answer.is_empty()
    {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for a in &dr.answer {
            if let Some(data) = &a.data {
                let ip = data.trim();
                if ip.parse::<IpAddr>().is_ok() && seen.insert(ip.to_string()) {
                    out.push(ip.to_string());
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    // Regex fallback: collect both IPv4 and IPv6 matches sorted by position
    let text = String::from_utf8_lossy(body);
    let mut matches: Vec<(usize, String)> = Vec::new();
    for m in IPV4_RE.find_iter(&text) {
        let ip = m.as_str();
        if ip.parse::<IpAddr>().is_ok() {
            matches.push((m.start(), ip.to_string()));
        }
    }
    for m in IPV6_RE.find_iter(&text) {
        let ip = m.as_str();
        if ip.parse::<IpAddr>().is_ok() {
            matches.push((m.start(), ip.to_string()));
        }
    }
    matches.sort_by_key(|(pos, _)| *pos);

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (_, ip) in matches {
        if seen.insert(ip.clone()) {
            out.push(ip);
        }
    }
    out
}

fn merge_ips4(
    cf_a: &[String],
    cf_aaaa: &[String],
    ali_a: &[String],
    ali_aaaa: &[String],
) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for ip in cf_a
        .iter()
        .chain(cf_aaaa.iter())
        .chain(ali_a.iter())
        .chain(ali_aaaa.iter())
    {
        if ip.parse::<IpAddr>().is_ok() && seen.insert(ip.clone()) {
            out.push(ip.clone());
        }
    }
    out
}

async fn resolve_system(host: &str) -> Option<String> {
    let host = host.to_string();
    tokio::task::spawn_blocking(move || {
        use std::net::ToSocketAddrs;
        let addr = format!("{}:443", host);
        if let Ok(addrs) = addr.to_socket_addrs() {
            for a in addrs {
                if a.is_ipv4() {
                    return Some(a.ip().to_string());
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

pub async fn resolve_host(host: &str) -> String {
    resolve_system(host).await.unwrap_or_default()
}

async fn fetch_ip_desc(ip: &str) -> String {
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(attempt * 500)).await;
        }
        if let Ok(desc) = do_fetch_ip_desc(ip).await {
            return desc;
        }
    }
    "lookup failed".to_string()
}

async fn do_fetch_ip_desc(ip: &str) -> Result<String, String> {
    let url = format!(
        "http://ip-api.com/json/{}?fields=status,city,regionName,country,as,org",
        ip
    );
    let client = http::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let info: IpInfo = resp.json().await.map_err(|e| e.to_string())?;
    if info.status != "success" {
        return Err(format!("ip-api status: {}", info.status));
    }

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
        loc = "unknown location".to_string();
    }
    let asn = if !info.as_field.is_empty() {
        &info.as_field
    } else {
        &info.org
    };
    if !asn.is_empty() {
        loc.push_str(&format!(" ({})", asn));
    }
    Ok(loc)
}

pub async fn fetch_info(target: &str) -> IpInfo {
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(attempt * 500)).await;
        }
        if let Ok(info) = do_fetch_info(target).await {
            return info;
        }
    }
    IpInfo::default()
}

async fn do_fetch_info(target: &str) -> Result<IpInfo, String> {
    let url = if target.is_empty() {
        "http://ip-api.com/json/?fields=status,query,as,isp,city,regionName,country".to_string()
    } else {
        format!(
            "http://ip-api.com/json/{}?fields=status,query,as,isp,org,city,regionName,country",
            target
        )
    };
    let client = http::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let info: IpInfo = resp.json().await.map_err(|e| e.to_string())?;
    if !info.status.is_empty() && info.status != "success" {
        return Err(format!("ip-api status: {}", info.status));
    }
    Ok(info)
}

async fn prompt_choice(
    count: usize,
    renderer: &Renderer,
    cancel: &tokio::sync::watch::Receiver<bool>,
) -> usize {
    let prompt = format!(
        "  \x1b[36m\x1b[1m[?]\x1b[0m Select endpoint [1-{}, Enter=1]: ",
        count
    );
    eprint!("{}", prompt);
    let _ = io::stderr().flush();

    // Read stdin in a blocking task so Ctrl+C can race against it
    let read_task = tokio::task::spawn_blocking(|| {
        let stdin = io::stdin();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).is_err() {
            return None;
        }
        Some(line)
    });

    let mut cancel_rx = cancel.clone();
    let line = tokio::select! {
        result = read_task => {
            match result {
                Ok(Some(l)) => l,
                _ => return 0,
            }
        }
        _ = cancel_rx.changed() => {
            renderer.warn("Interrupted.");
            return 0;
        }
    };

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return 0;
    }
    match trimmed.parse::<usize>() {
        Ok(n) if n >= 1 && n <= count => n - 1,
        _ => {
            renderer.warn(&format!("Invalid selection '{}', fallback to 1.", trimmed));
            0
        }
    }
}
