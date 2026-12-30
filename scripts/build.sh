#!/usr/bin/env bash
set -euo pipefail

# ── Configuration ──────────────────────────────────────────────────────
BINARY="speedtest-rust"
DIST="dist"

VERSION="${VERSION:-$(git describe --tags --always 2>/dev/null || echo "dev")}"

PLATFORMS=(
  "x86_64-unknown-linux-gnu:linux-amd64"
  "aarch64-unknown-linux-gnu:linux-arm64"
  "x86_64-unknown-linux-musl:linux-amd64-musl"
  "aarch64-unknown-linux-musl:linux-arm64-musl"
  "x86_64-apple-darwin:darwin-amd64"
  "aarch64-apple-darwin:darwin-arm64"
  "x86_64-pc-windows-gnu:windows-amd64"
)

# ── Build ──────────────────────────────────────────────────────────────
rm -rf "${DIST}"
mkdir -p "${DIST}"

echo "Building ${BINARY} ${VERSION} ..."

for platform in "${PLATFORMS[@]}"; do
  TARGET="${platform%%:*}"
  SUFFIX="${platform##*:}"
  output="${DIST}/${BINARY}-${SUFFIX}"
  if [[ "${SUFFIX}" == *"windows"* ]]; then
    output="${output}.exe"
  fi

  echo "  → ${TARGET} (${SUFFIX})"

  # musl targets need a musl C toolchain (for ring); zig provides one
  build_cmd=build
  if [[ "${TARGET}" == *-musl ]]; then
    build_cmd=zigbuild
  fi

  # Set linker for cross-compilation targets
  case "${TARGET}" in
    aarch64-unknown-linux-gnu)
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
      ;;
    x86_64-pc-windows-gnu)
      export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
      ;;
  esac

  cargo "${build_cmd}" --release --target "${TARGET}" 2>/dev/null || {
    echo "    ⚠ Skipped ${TARGET} (not available)"
    continue
  }

  # Find the binary
  if [[ "${SUFFIX}" == *"windows"* ]]; then
    cp "target/${TARGET}/release/${BINARY}.exe" "${output}"
  else
    cp "target/${TARGET}/release/${BINARY}" "${output}"
  fi
done

# ── Checksums ──────────────────────────────────────────────────────────
echo "Generating checksums ..."
cd "${DIST}"
shasum -a 256 "${BINARY}"-* > checksums-sha256.txt 2>/dev/null || sha256sum "${BINARY}"-* > checksums-sha256.txt
cd ..

echo "Done. Artifacts in ${DIST}/:"
ls -lh "${DIST}/"
