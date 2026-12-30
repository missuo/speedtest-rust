#!/bin/bash

set -e

REPO="missuo/speedtest-rust"
INSTALL_DIR="/usr/local/bin"
BINARY_NAME="speedtest-rust"

usage() {
    echo "Usage: $0 [install|update|uninstall]"
    echo "  install   Install or update to the latest version (default)"
    echo "  update    Same as install"
    echo "  uninstall Remove speedtest-rust"
}

do_uninstall() {
    if [ ! -f "${INSTALL_DIR}/${BINARY_NAME}" ]; then
        echo "speedtest-rust is not installed in ${INSTALL_DIR}"
        exit 0
    fi
    echo "Removing ${INSTALL_DIR}/${BINARY_NAME}..."
    if [ -w "$INSTALL_DIR" ]; then
        rm -f "${INSTALL_DIR}/${BINARY_NAME}"
    else
        echo "Need sudo permission to remove from $INSTALL_DIR"
        sudo rm -f "${INSTALL_DIR}/${BINARY_NAME}"
    fi
    echo "Uninstall complete."
}

do_install() {
    # Detect OS and architecture
    OS=$(uname -s | tr '[:upper:]' '[:lower:]')
    ARCH=$(uname -m)

    case "$ARCH" in
        x86_64|amd64)
            ARCH="amd64"
            ;;
        aarch64|arm64)
            ARCH="arm64"
            ;;
        *)
            echo "Unsupported architecture: $ARCH"
            exit 1
            ;;
    esac

    case "$OS" in
        linux)
            ;;
        darwin)
            ;;
        *)
            echo "Unsupported operating system: $OS"
            exit 1
            ;;
    esac

    TARGET="${OS}-${ARCH}"

    # Alpine, OpenWrt and other musl systems need the static build
    if [ "$OS" = "linux" ] && ls /lib/ld-musl-* >/dev/null 2>&1; then
        TARGET="${TARGET}-musl"
    fi

    echo "Detected platform: $TARGET"

    # Check if already installed
    if [ -f "${INSTALL_DIR}/${BINARY_NAME}" ]; then
        echo "speedtest-rust is already installed, updating to latest version..."
    fi

    # Get latest release tag
    LATEST_TAG=$(curl -s "https://api.github.com/repos/${REPO}/releases/latest" | grep '"tag_name":' | sed -E 's/.*"([^"]+)".*/\1/')

    if [ -z "$LATEST_TAG" ]; then
        echo "Failed to get latest release tag"
        exit 1
    fi

    echo "Latest version: $LATEST_TAG"

    # Download URL
    DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${LATEST_TAG}/speedtest-${TARGET}"

    echo "Downloading from: $DOWNLOAD_URL"

    # Create temp directory
    TEMP_DIR=$(mktemp -d)
    trap "rm -rf $TEMP_DIR" EXIT

    curl -fL -o "${TEMP_DIR}/${BINARY_NAME}" "$DOWNLOAD_URL"
    chmod +x "${TEMP_DIR}/${BINARY_NAME}"

    # Install
    echo "Installing to ${INSTALL_DIR}/${BINARY_NAME}..."
    if [ -w "$INSTALL_DIR" ]; then
        mv "${TEMP_DIR}/${BINARY_NAME}" "${INSTALL_DIR}/${BINARY_NAME}"
    else
        echo "Need sudo permission to install to $INSTALL_DIR"
        sudo mv "${TEMP_DIR}/${BINARY_NAME}" "${INSTALL_DIR}/${BINARY_NAME}"
    fi

    echo "Installation complete! (${LATEST_TAG})"
    echo "Run 'speedtest-rust --help' to get started"
}

# Parse command
ACTION="${1:-install}"

case "$ACTION" in
    install|update)
        do_install
        ;;
    uninstall)
        do_uninstall
        ;;
    -h|--help|help)
        usage
        ;;
    *)
        echo "Unknown action: $ACTION"
        usage
        exit 1
        ;;
esac
