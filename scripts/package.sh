#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
mkdir -p dist
notices() {
  mkdir -p "$1/pdfium"
  cp LICENSE README.md "$1/"
  cp -R pdfium/LICENSE pdfium/licenses "$1/pdfium/"
  mkdir -p "$1/docs"
  cp docs/review.png docs/ai.png docs/batch.png docs/sample.pdf docs/reviewed.pdf docs/walkthrough.gif "$1/docs/"
}
if [[ "$(uname -s)" == Darwin ]]; then
  root="dist/Paper Review.app/Contents"
  mkdir -p "$root/MacOS" "$root/Frameworks"
  cp target/release/paper-review "$root/MacOS/"
  cp pdfium/lib/libpdfium.dylib "$root/Frameworks/"
  notices "$root/Resources"
  cat > "$root/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>paper-review</string>
<key>CFBundleIdentifier</key><string>io.github.rozwer.paper-review</string>
<key>CFBundleName</key><string>Paper Review</string>
<key>CFBundleShortVersionString</key><string>0.3.0</string>
<key>CFBundleVersion</key><string>3</string>
<key>CFBundleLocalizations</key><array><string>ja</string><string>en</string><string>zh-Hans</string><string>zh-Hant</string></array>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
PLIST
  codesign --force --deep --sign - "dist/Paper Review.app"
  codesign --verify --deep --strict "dist/Paper Review.app"
  ditto -c -k --keepParent --norsrc "dist/Paper Review.app" dist/Paper-Review-macOS-arm64.zip
else
  mkdir -p dist/Paper-Review
  cp target/release/paper-review.exe pdfium/bin/pdfium.dll dist/Paper-Review/
  cargo build --release --locked --features windowed
  cp target/release/paper-review.exe "dist/Paper-Review/Paper Review.exe"
  notices dist/Paper-Review
  powershell.exe -NoProfile -Command 'Compress-Archive -Path dist/Paper-Review -DestinationPath dist/Paper-Review-Windows-x64.zip -Force'
fi
