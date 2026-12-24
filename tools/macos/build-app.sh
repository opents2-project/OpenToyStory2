#!/usr/bin/env bash
# Builds OpenToyStory2.app for macOS: target/macos/OpenToyStory2.app and a zip of it.
#
#   tools/macos/build-app.sh               # this Mac's architecture
#   tools/macos/build-app.sh --universal   # Apple Silicon and Intel in one app
#
# Needs Rust (rustup) and the Xcode command line tools (xcode-select --install).
# The app is signed ad hoc, not notarised: on first launch, right-click it and choose Open.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

universal=0
[[ "${1:-}" == "--universal" ]] && universal=1

version="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' crates/launcher/Cargo.toml | head -1)"
echo "OpenToyStory2 $version"

# Keep the builder's home folder (and so their user name) out of the executables.
export RUSTFLAGS="--remap-path-prefix=$HOME=build ${RUSTFLAGS:-}"
# Oldest macOS the app runs on (wgpu needs Metal; 11 is the first with Apple Silicon).
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

bins=(opents2 ts2-viewer)
out="target/macos"
app="$out/OpenToyStory2.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

if [[ $universal == 1 ]]; then
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    rustup target add "${targets[@]}"
    for t in "${targets[@]}"; do
        cargo build --release --target "$t" --bin opents2 --bin ts2-viewer
    done
    for b in "${bins[@]}"; do
        lipo -create -output "$app/Contents/MacOS/$b" "target/aarch64-apple-darwin/release/$b" "target/x86_64-apple-darwin/release/$b"
    done
else
    cargo build --release --bin opents2 --bin ts2-viewer
    for b in "${bins[@]}"; do
        cp "target/release/$b" "$app/Contents/MacOS/$b"
    done
fi

# The example mods, copied into the player's mods folder on first run (paths::bundled_mods_dir).
cp -R mods "$app/Contents/Resources/mods"

# The icon: the token on macOS's rounded-square tile (tools/icon/make_macos_icon.py).
iconset="$out/AppIcon.iconset"
rm -rf "$iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon/opents2-macos-1024.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
    sips -z $((s * 2)) $((s * 2)) assets/icon/opents2-macos-1024.png --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$iconset"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>OpenToyStory2</string>
    <key>CFBundleDisplayName</key><string>OpenToyStory2</string>
    <key>CFBundleIdentifier</key><string>io.github.opents2-project.OpenToyStory2</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleExecutable</key><string>opents2</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>GCSupportsControllerUserInteraction</key><true/>
</dict>
</plist>
PLIST

# Ad hoc signature: Apple Silicon refuses to run unsigned code.
codesign --force --deep --sign - "$app"

zip="$out/OpenToyStory2-$version-macos.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
echo "Built $app"
echo "Built $zip"
