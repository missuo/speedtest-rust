# speedtest-rust

> Speedtest.net CLI alternative  
> Supports single-thread, multi-thread download/upload, and latency sampling  
> Based on Apple CDN

## Quick Start

Single binary, zero external dependencies.

### macOS (Homebrew)

```bash
brew tap owo-network/brew
brew install owo-network/brew/speedtest-rust
```

### Linux

```bash
curl -fsSL https://raw.githubusercontent.com/missuo/speedtest-rust/main/install.sh | bash
```

Or download the pre-built binary from [Releases](https://github.com/missuo/speedtest-rust/releases/latest).

### Build from Source

```bash
# Run directly
cargo run

# Build release binary
cargo build --release
./target/release/speedtest

# Show help
./speedtest --help
```

## Usage

### Run a full speed test (default config)

```bash
./speedtest
```

### Custom parameters

```bash
# Via environment variables
TIMEOUT=5 MAX=1G THREADS=8 LATENCY_COUNT=10 ./speedtest

# Via command-line flags (override env vars)
./speedtest --timeout 5 --max 1G --threads 8 --latency-count 10
```

## Environment Variables

| Variable        | Default             | Description                                                    |
| --------------- | ------------------- | -------------------------------------------------------------- |
| `DL_URL`        | Apple CDN large URL | Download test URL                                              |
| `UL_URL`        | Apple CDN slurp URL | Upload test URL                                                |
| `LATENCY_URL`   | Apple CDN small URL | Latency test URL                                               |
| `MAX`           | `2G`                | Per-thread transfer cap (supports K/M/G/T and KiB/MiB/GiB/TiB) |
| `TIMEOUT`       | `10`                | Per-thread timeout in seconds                                  |
| `THREADS`       | `4`                 | Concurrent thread count                                        |
| `LATENCY_COUNT` | `20`                | Idle latency sample count                                      |

## Command-Line Flags (override env vars)

| Flag              | Env Var         | Description                   |
| ----------------- | --------------- | ----------------------------- |
| `--dl-url`        | `DL_URL`        | Download test URL             |
| `--ul-url`        | `UL_URL`        | Upload test URL               |
| `--latency-url`   | `LATENCY_URL`   | Latency test URL              |
| `--max`           | `MAX`           | Per-thread transfer cap       |
| `--timeout`       | `TIMEOUT`       | Per-thread timeout in seconds |
| `--threads`       | `THREADS`       | Concurrent thread count       |
| `--latency-count` | `LATENCY_COUNT` | Latency sample count          |

## Output Modes

- **TTY** (direct terminal): Colored output with real-time progress refresh (`\r` overwrite)
- **Non-TTY** (pipe / CI): Plain text output, no ANSI escapes, no progress lines

## Exit Codes

| Code | Meaning                                                       |
| ---- | ------------------------------------------------------------- |
| 0    | All tests passed                                              |
| 1    | Configuration error (invalid arguments)                       |
| 2    | Completed but some lookups degraded (e.g. ip-api unreachable) |
| 130  | Interrupted by signal (Ctrl+C)                                |

## Endpoint Selection

1. Concurrently queries Cloudflare DoH and AliDNS DoH for `mensura.cdn-apple.com` A records (1s timeout each).
2. Merges results: CF first, Ali second, deduplicated as candidate list.
3. Falls back to system DNS **only** when both DoH providers time out.
4. Queries ip-api for each IP's geo/ASN information.
5. Interactive terminals allow manual endpoint selection; non-interactive defaults to #1.
6. Pins the selected endpoint via reqwest `resolve` (equivalent to `curl --resolve`).

## Project Structure

```
src/
  main.rs        Entry point, signal handling
  config.rs      Config loading, validation, size parsing
  endpoint.rs    Dual DoH (CF+Ali) resolution + ip-api geo info + endpoint selection
  latency.rs     Idle/loaded latency sampling & statistics
  transfer.rs    Download/upload transfer (single/multi-thread, dual limits)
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

# Release build
cargo build --release

# Cross-platform build (outputs to dist/)
bash scripts/build.sh
```

## CI / CD

- **CI** ([.github/workflows/ci.yml](.github/workflows/ci.yml)): Triggered on push/PR, runs format check, clippy, and tests on macOS + Linux.
- **Release** ([.github/workflows/release.yml](.github/workflows/release.yml)): Triggered on `v*` tags, runs tests then builds 5-platform binaries + sha256 checksums, uploads to GitHub Release.

## References

- [iNetSpeed-CLI](https://github.com/tsosunchia/iNetSpeed-CLI) - Speedtest CLI using Cloudflare Workers

## License

This project is licensed under **GNU General Public License v3.0 (GPL-3.0-or-later)**.
