#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

REPO="${1:-GoogleOpenSourced/yt-cli}"
TAG="${2:-v0.2.0}"

echo "==> 1/5 Ensuring git & gh are ready in Termux (no yt-dlp/ffmpeg/rust needed)..."
pkg install -y git gh curl unzip >/dev/null 2>&1 || true

if ! gh auth status >/dev/null 2>&1; then
  echo "==> Please log in to GitHub (GoogleOpenSourced):"
  gh auth login
fi

if [ -z "$(git config --global user.name || true)" ]; then
  git config --global user.name "GoogleOpenSourced"
fi
if [ -z "$(git config --global user.email || true)" ]; then
  git config --global user.email "GoogleOpenSourced@users.noreply.github.com"
fi

if [ -d "./yt-cli" ] && [ -f "./yt-cli/Cargo.toml" ]; then
  cd ./yt-cli
elif [ ! -f "./Cargo.toml" ]; then
  echo "Error: Run this script inside the 'yt-cli' folder (or right next to it)." >&2
  exit 1
fi

echo "==> 2/5 Committing pure-Rust yt-cli..."
if [ ! -d ".git" ]; then
  git init -b main
fi
git add -A
git commit -m "Release ${TAG} (pure Rust zero-deps)" || echo "Nothing new to commit."

echo "==> 3/5 Creating/pushing GitHub repo '${REPO}' and tag ${TAG}..."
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

git tag -f "$TAG"
git push -f origin "$TAG"

echo "==> 4/5 Listening for GitHub Actions build..."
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

echo "==> 5/5 Downloading tiny pure-Rust binary (~4 MB) and launching yt-cli..."
BIN_PATH="${PREFIX}/bin/yt-cli"
curl -fsSL "$ASSET_URL" -o "$BIN_PATH"
chmod +x "$BIN_PATH"

exec "$BIN_PATH"
