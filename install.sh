#!/bin/bash

set -e

REPO="missuo/speedtest-rust"
INSTALL_DIR="/usr/local/bin"
BINARY_NAME="speedtest"

# Detect OS and architecture
OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)

case "$ARCH" in
    x86_64)
        ARCH="x86_64"
        ;;
    aarch64|arm64)
        ARCH="aarch64"
        ;;
    *)
        echo "Unsupported architecture: $ARCH"
        exit 1
        ;;
esac

case "$OS" in
    linux)
        OS="linux"
        ;;
    darwin)
        OS="macos"
        ;;
    *)
        echo "Unsupported operating system: $OS"
        exit 1
        ;;
esac

TARGET="${ARCH}-${OS}"

echo "Detected platform: $TARGET"

# Get latest release tag
LATEST_TAG=$(curl -s "https://api.github.com/repos/${REPO}/releases/latest" | grep '"tag_name":' | sed -E 's/.*"([^"]+)".*/\1/')

if [ -z "$LATEST_TAG" ]; then
    echo "Failed to get latest release tag"
    exit 1
fi

echo "Latest version: $LATEST_TAG"

# Download URL
DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${LATEST_TAG}/speedtest-${TARGET}.tar.gz"

# Create temp directory
TEMP_DIR=$(mktemp -d)
trap "rm -rf $TEMP_DIR" EXIT

echo "Downloading from: $DOWNLOAD_URL"
curl -L -o "${TEMP_DIR}/speedtest.tar.gz" "$DOWNLOAD_URL"

# Extract
echo "Extracting..."
tar -xzf "${TEMP_DIR}/speedtest.tar.gz" -C "$TEMP_DIR"

# Install
echo "Installing to ${INSTALL_DIR}/${BINARY_NAME}..."
if [ -w "$INSTALL_DIR" ]; then
    mv "${TEMP_DIR}/speedtest" "${INSTALL_DIR}/${BINARY_NAME}"
    chmod +x "${INSTALL_DIR}/${BINARY_NAME}"
else
    echo "Need sudo permission to install to $INSTALL_DIR"
    sudo mv "${TEMP_DIR}/speedtest" "${INSTALL_DIR}/${BINARY_NAME}"
    sudo chmod +x "${INSTALL_DIR}/${BINARY_NAME}"
fi

echo "Installation complete!"
echo "Run 'speedtest --help' to get started"
