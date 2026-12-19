#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -s)-$(uname -m)" in
 Darwin-arm64) platform=mac-arm64; sha=ff8b91a67548f723170700a4b6ca68d4facf40c12996b503f33b7a8b440fbc45 ;;
 MINGW*-x86_64|MSYS*-x86_64) platform=win-x64; sha=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489 ;;
 *) echo "Use Apple Silicon macOS or Windows x64 Git Bash"; exit 1 ;;
esac
mkdir -p pdfium
file=pdfium/pdfium-$platform.tgz
curl -fsSL --retry 3 "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8206/pdfium-$platform.tgz" -o "$file"
if command -v sha256sum >/dev/null; then
  echo "$sha  $file" | sha256sum -c -
else
  echo "$sha  $file" | shasum -a 256 -c -
fi
tar -xzf "$file" -C pdfium
