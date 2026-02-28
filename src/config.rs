use clap::Parser;
use regex::Regex;
use std::sync::LazyLock;

pub const DEFAULT_DL_URL: &str = "https://mensura.cdn-apple.com/api/v1/gm/large";
pub const DEFAULT_UL_URL: &str = "https://mensura.cdn-apple.com/api/v1/gm/slurp";
pub const DEFAULT_LATENCY_URL: &str = "https://mensura.cdn-apple.com/api/v1/gm/small";
pub const DEFAULT_MAX: &str = "2G";
pub const DEFAULT_TIMEOUT: u64 = 10;
pub const DEFAULT_THREADS: usize = 4;
pub const DEFAULT_LATENCY_COUNT: usize = 20;
pub const USER_AGENT: &str = "networkQuality/194.80.3 CFNetwork/3860.400.51 Darwin/25.3.0";

#[derive(Parser, Debug, Clone)]
#[command(
    name = "speedtest",
    about = "Speedtest CLI alternative based on Apple CDN",
    version,
    disable_version_flag = true
)]
pub struct CliArgs {
    /// Per-thread transfer cap, e.g. 2G/500M/1GiB
    #[arg(long = "max")]
    pub max: Option<String>,

    /// Per-thread timeout in seconds, 1-120
    #[arg(long = "timeout")]
    pub timeout: Option<u64>,

    /// Concurrent threads, 1-64 (default: 4)
    #[arg(long = "threads")]
    pub threads: Option<usize>,

    /// Use single-thread mode instead of multi-thread
    #[arg(long = "single")]
    pub single: bool,

    /// Latency sample count, 1-100
    #[arg(long = "latency-count")]
    pub latency_count: Option<usize>,

    /// Show version
    #[arg(short = 'v', long = "version", action = clap::ArgAction::Version)]
    pub version: (),
}

#[derive(Debug, Clone)]
pub struct Config {
    pub dl_url: String,
    pub ul_url: String,
    pub latency_url: String,
    pub max: String,
    pub max_bytes: i64,
    pub timeout: u64,
    pub threads: usize,
    pub single: bool,
    pub latency_count: usize,
}

impl Config {
    pub fn summary(&self) -> String {
        format!(
            "timeout={}s  max={}  threads={}  latency_count={}",
            self.timeout, self.max, self.threads, self.latency_count
        )
    }
}

fn env_or(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

fn env_int(key: &str, fallback: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}

fn env_usize(key: &str, fallback: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}

pub fn load() -> Result<Config, String> {
    let args = CliArgs::parse();

    let dl_url = DEFAULT_DL_URL.to_string();
    let ul_url = DEFAULT_UL_URL.to_string();
    let latency_url = DEFAULT_LATENCY_URL.to_string();
    let max = args.max.unwrap_or_else(|| env_or("MAX", DEFAULT_MAX));
    let timeout = args
        .timeout
        .unwrap_or_else(|| env_int("TIMEOUT", DEFAULT_TIMEOUT));
    let mut threads = args
        .threads
        .unwrap_or_else(|| env_usize("THREADS", DEFAULT_THREADS));
    let latency_count = args
        .latency_count
        .unwrap_or_else(|| env_usize("LATENCY_COUNT", DEFAULT_LATENCY_COUNT));

    let single = args.single;
    if single {
        threads = 1;
    }

    let max_bytes = parse_size(&max).map_err(|e| format!("invalid MAX {:?}: {}", max, e))?;

    if max_bytes <= 0 {
        return Err("MAX must be > 0".to_string());
    }
    if timeout == 0 || timeout > 120 {
        return Err("TIMEOUT must be 1-120".to_string());
    }
    if threads == 0 || threads > 64 {
        return Err("THREADS must be 1-64".to_string());
    }
    if latency_count == 0 || latency_count > 100 {
        return Err("LATENCY_COUNT must be 1-100".to_string());
    }

    Ok(Config {
        dl_url,
        ul_url,
        latency_url,
        max,
        max_bytes,
        timeout,
        threads,
        single,
        latency_count,
    })
}

static SIZE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*([\d.]+)\s*([a-z]*)\s*$").unwrap());

pub fn parse_size(s: &str) -> Result<i64, String> {
    let caps = SIZE_RE
        .captures(s)
        .ok_or_else(|| format!("cannot parse size {:?}", s))?;
    let num: f64 = caps[1]
        .parse()
        .map_err(|e| format!("invalid number: {}", e))?;
    let unit = caps.get(2).map_or("", |m| m.as_str());
    if unit.is_empty() {
        return Ok(num as i64);
    }
    let mul: i64 = match unit.to_lowercase().as_str() {
        "k" | "kb" => 1000,
        "m" | "mb" => 1_000_000,
        "g" | "gb" => 1_000_000_000,
        "t" | "tb" => 1_000_000_000_000,
        "kib" => 1024,
        "mib" => 1024 * 1024,
        "gib" => 1024 * 1024 * 1024,
        "tib" => 1024 * 1024 * 1024 * 1024,
        _ => return Err(format!("unknown unit {:?}", unit)),
    };
    Ok((num * mul as f64) as i64)
}

pub fn human_bytes(b: i64) -> String {
    if b >= 1 << 30 {
        format!("{:.2} GiB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{:.1} MiB", b as f64 / (1u64 << 20) as f64)
    } else if b >= 1 << 10 {
        format!("{:.0} KiB", b as f64 / (1u64 << 10) as f64)
    } else {
        format!("{} B", b)
    }
}
