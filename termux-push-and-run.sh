#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

REPO="${1:-GoogleOpenSourced/yt-cli}"
TAG="${2:-v0.1.0}"

echo "==> 1/6 Installing required Termux tools (git, gh, curl, unzip, ffmpeg, yt-dlp)..."
pkg update -y >/dev/null 2>&1 || true
pkg install -y git gh curl unzip ffmpeg python >/dev/null 2>&1 || true
if ! command -v yt-dlp >/dev/null 2>&1; then
  pip install -U yt-dlp
fi

# Ensure GitHub CLI is authenticated
if ! gh auth status >/dev/null 2>&1; then
  echo "==> Please log in to GitHub (GoogleOpenSourced):"
  gh auth login
fi

# Ensure git identity exists
if [ -z "$(git config --global user.name || true)" ]; then
  git config --global user.name "GoogleOpenSourced"
fi
if [ -z "$(git config --global user.email || true)" ]; then
  git config --global user.email "GoogleOpenSourced@users.noreply.github.com"
fi

# Move into yt-cli project directory if running from parent folder
if [ -d "./yt-cli" ] && [ -f "./yt-cli/Cargo.toml" ]; then
  cd ./yt-cli
elif [ ! -f "./Cargo.toml" ]; then
  echo "Error: Run this script inside the 'yt-cli' folder (or right next to it)." >&2
  exit 1
fi

echo "==> 2/6 Initializing git repository..."
if [ ! -d ".git" ]; then
  git init -b main
fi
git add -A
git commit -m "Release ${TAG}" || echo "Nothing new to commit."

echo "==> 3/6 Creating GitHub repo '${REPO}' (if it doesn't exist) and pushing..."
if gh repo view "$REPO" >/dev/null 2>&1; then
  if git remote get-url origin >/dev/null 2>&1; then
    git remote set-url origin "https://github.com/${REPO}.git"
  else
    git remote add origin "https://github.com/${REPO}.git"
  fi
  git push -u origin main
else
  gh repo create "$REPO" --public --source=. --remote=origin --push
fi

echo "==> 4/6 Pushing tag ${TAG} to trigger GitHub Actions release build..."
git tag -f "$TAG"
git push -f origin "$TAG"

echo "==> 5/6 Listening for GitHub Actions build to complete..."
sleep 5
RUN_ID=""
for _ in $(seq 1 20); do
  RUN_ID="$(gh run list --repo "$REPO" --limit 1 --json databaseId --jq '.[0].databaseId' 2>/dev/null || true)"
  if [ -n "$RUN_ID" ]; then
    break
  fi
  sleep 3
done

if [ -n "$RUN_ID" ]; then
  gh run watch "$RUN_ID" --repo "$REPO" --exit-status
fi

ASSET_URL="https://github.com/${REPO}/releases/download/${TAG}/yt-cli-linux-aarch64"
ATTEMPTS=0
until curl -fsSLI "$ASSET_URL" >/dev/null 2>&1; do
  ATTEMPTS=$((ATTEMPTS + 1))
  if [ "$ATTEMPTS" -ge 60 ]; then
    echo "Timed out waiting for release asset: $ASSET_URL" >&2
    exit 1
  fi
  printf "."
  sleep 4
done
echo ""

echo "==> 6/6 Downloading built ARM64 binary and launching yt-cli in Termux..."
BIN_PATH="${PREFIX}/bin/yt-cli"
curl -fsSL "$ASSET_URL" -o "$BIN_PATH"
chmod +x "$BIN_PATH"

exec "$BIN_PATH"
