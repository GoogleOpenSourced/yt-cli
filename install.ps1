# One-line runner for Windows PowerShell:
#   irm https://raw.githubusercontent.com/GoogleOpenSourced/yt-cli/main/install.ps1 | iex

$ErrorActionPreference = "Stop"

$Repo = "GoogleOpenSourced/yt-cli"
$Asset = "yt-cli-windows-x86_64.exe"
$Url = "https://github.com/$Repo/releases/latest/download/$Asset"

$InstallDir = Join-Path $env:LOCALAPPDATA "yt-cli"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$ExePath = Join-Path $InstallDir "yt-cli.exe"

Write-Host "Downloading yt-cli..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $Url -OutFile $ExePath -UseBasicParsing

Write-Host "Launching yt-cli (yt-dlp & ffmpeg will auto-setup on first run)..." -ForegroundColor Green
& $ExePath
