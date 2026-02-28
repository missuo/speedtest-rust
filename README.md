# speedtest-rust

> Speedtest.net CLI alternative with single/multi-thread download/upload and latency sampling
> Powered by Apple CDN with domestic China network coverage

Single binary, zero external dependencies. Unlike traditional Speedtest tools, leverages Apple CDN's domestic China nodes for more stable and accurate measurements.

## Quick Start

### macOS (Homebrew)

```bash
brew tap owo-network/brew
brew install owo-network/brew/speedtest-rust
```

### Linux (One-liner)

```bash
# Install or update
bash <(curl -Ls https://s.ee/str)

# Uninstall
bash <(curl -Ls https://s.ee/str) uninstall
```

### Pre-built Binaries

Download from [Releases](https://github.com/missuo/speedtest-rust/releases/latest).

### Build from Source

```bash
# Run directly
cargo run

# Build release binary
cargo build --release
./target/release/speedtest-rust --help
```

## Usage

### Basic Speed Test

```bash
speedtest-rust
```

### Custom Parameters

```bash
# Environment variables
TIMEOUT=5 MAX=1G THREADS=8 LATENCY_COUNT=10 speedtest-rust

# Command-line flags (override env vars)
speedtest-rust --timeout 5 --max 1G --threads 8 --latency-count 10

# Single-thread mode
speedtest-rust --single
```

## Features

| Feature | Description |
|---------|-------------|
| **Dual DoH Resolution** | Concurrent Cloudflare + AliDNS queries with deduplication and system DNS fallback |
| **Smart Endpoint Selection** | Auto Geo/ASN lookup with interactive node selection |
| **Multi-thread Testing** | Concurrent download/upload, default 4 threads |
| **Latency Sampling** | Idle/loaded latency with jitter calculation |
| **Adaptive Output** | TTY with colors and live refresh; pipe/CI plain text |

## Configuration

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `MAX` | `2G` | Per-thread transfer cap (K/M/G/T supported) |
| `TIMEOUT` | `10` | Per-thread timeout in seconds |
| `THREADS` | `4` | Concurrent thread count |
| `LATENCY_COUNT` | `20` | Latency sample count |

### CLI Flags

| Flag | Env Var | Description |
|------|---------|-------------|
| `--max` | `MAX` | Per-thread transfer cap |
| `--timeout` | `TIMEOUT` | Timeout in seconds |
| `--threads` | `THREADS` | Thread count |
| `--single` | — | Use single-thread mode |
| `--latency-count` | `LATENCY_COUNT` | Latency samples |

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Configuration error (invalid arguments) |
| 2 | Degraded completion (e.g., ip-api unreachable) |
| 130 | Interrupted by signal (Ctrl+C) |

## How It Works

### Endpoint Discovery

1. Concurrently queries Cloudflare DoH and AliDNS DoH for `mensura.cdn-apple.com` A + AAAA records (4 parallel queries, 1s timeout each)
2. Merges results: CF-A → CF-AAAA → Ali-A → Ali-AAAA, deduplicated
3. Falls back to system DNS only when both DoH providers time out
4. Queries ip-api for Geo/ASN info of each IP
5. Interactive terminals allow manual selection; non-interactive defaults to #1
6. Pins selected endpoint via reqwest `resolve` (equivalent to `curl --resolve`)

### Project Structure

```
src/
  main.rs        Entry point, signal handling
  config.rs      Config loading, validation, size parsing
  endpoint.rs    Dual DoH resolution + ip-api Geo/ASN + selection
  latency.rs     Idle/loaded latency sampling & statistics
  transfer.rs    Download/upload (single/multi-thread, dual limits)
  runner.rs      Test pipeline orchestration
  render.rs      TTY/Plain renderer
```

## Development

```bash
# Format
cargo fmt

# Lint
cargo clippy --all-targets -- -D warnings

# Test
cargo test --all

# Cross-platform build (outputs to dist/)
bash scripts/build.sh
```

## CI/CD

- **CI** ([.github/workflows/ci.yml](.github/workflows/ci.yml)): Triggered on push/PR, runs format check, clippy, tests on macOS + Linux
- **Release** ([.github/workflows/release.yml](.github/workflows/release.yml)): Triggered on `v*` tags, builds 5-platform binaries + SHA256 checksums, uploads to GitHub Release

## References

This project is a Rust rewrite of [iNetSpeed-CLI](https://github.com/tsosunchia/iNetSpeed-CLI) (Go), with the following improvements:

- IPv6 DoH support (concurrent A + AAAA queries)
- Per-thread upload rollback (fixes multi-thread upload fault accounting)
- Single static binary with zero runtime dependencies

## License

[GPL-3.0-or-later](LICENSE)
