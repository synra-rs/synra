#!/usr/bin/env bash
# Build on a native runner and refuse to label a binary for the wrong CPU.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=${1:?expected arm64 or x86_64}
version=${2:?expected a version}
[[ "$(uname -m)" == "$arch" && "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
cargo build --release --locked -p synra-desktop
app=target/macos/Synra.app
exe="$app/Contents/MacOS/Synra"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 target/release/synra-desktop "$exe"
# lipo treats every argument after -verify_arch as an architecture.
lipo "$exe" -verify_arch "$arch"

plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleName -string Synra "$plist"
plutil -insert CFBundleIdentifier -string com.synra.app "$plist"
plutil -insert CFBundleExecutable -string Synra "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
plutil -insert NSLocalNetworkUsageDescription -string 'Discover nearby Synra devices and transfer files.' "$plist"
plutil -lint "$plist"
# Ad hoc signing supports Apple Silicon without claiming Developer ID notarization.
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
archive="target/macos/Synra-$version-macos-$arch.zip"
ditto -c -k --keepParent "$app" "$archive"
unzip -tq "$archive"
