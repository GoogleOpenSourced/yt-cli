#!/usr/bin/env sh
# One-line runner for macOS, Linux, and Termux (Android):
#   curl -fsSL https://raw.githubusercontent.com/GoogleOpenSourced/yt-cli/main/install.sh | sh

set -eu

REPO="GoogleOpenSourced/yt-cli"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)
    case "$ARCH" in
      aarch64|arm64) ASSET="yt-cli-linux-aarch64" ;;
      *) ASSET="yt-cli-linux-x86_64" ;;
    esac
    ;;
  Darwin)
    if [ "$ARCH" = "arm64" ]; then
      ASSET="yt-cli-macos-aarch64"
    else
      ASSET="yt-cli-macos-x86_64"
    fi
    ;;
  *)
    echo "Unsupported OS: $OS" >&2
    exit 1
    ;;
esac

if [ -n "${PREFIX:-}" ] && [ -d "${PREFIX}/bin" ]; then
  INSTALL_DIR="${PREFIX}/bin"
else
  INSTALL_DIR="${HOME}/.local/bin"
  mkdir -p "$INSTALL_DIR"
fi

BIN_PATH="${INSTALL_DIR}/yt-cli"
URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"

echo "Downloading yt-cli (${ASSET})..."
curl -fsSL "$URL" -o "$BIN_PATH"
chmod +x "$BIN_PATH"

echo "Launching yt-cli..."
exec "$BIN_PATH" < /dev/tty
