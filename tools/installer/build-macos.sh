#!/usr/bin/env bash
# Builds the macOS release into target/dist/ (experimental: built by CI, not yet tested by us):
#   DannexDownloadManager-<version>-macos-arm64-experimental.dmg   Apple Silicon
#   DannexDownloadManager-<version>-macos-x86_64-experimental.dmg  Intel
# One app per processor, each half the size of a universal one (#25), ad-hoc signed: without an
# Apple Developer ID, macOS asks before the first start (right-click the app -> Open).
# The app carries the Safari extension (tools/safari). Safari loads an ad-hoc signed one only with
# Develop -> Allow Unsigned Extensions (each time Safari starts); signed with a Developer ID
# (MDM_MACOS_IDENTITY="Developer ID Application: ..."), it is an ordinary extension.
# MDM_NOTARY_PROFILE=<name> (a `xcrun notarytool store-credentials` profile) also has Apple notarize
# the app and the .dmg: Safari ignores a Developer ID extension that isn't.
# Needs: macOS with Xcode's command line tools (swiftc), rustup, pwsh (the extension).
#   tools/installer/build-macos.sh [--no-build]
# MDM_MACOS_ARCH=arm64 or x86_64 builds that one only (the release builds each on its own runner,
# at the same time).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
dist="$root/target/dist"
version="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -1)"
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
programs=(dannexdownloadmanager dannexdownloadmanager-nmhost dannexdownloadmanager-cli dannexdownloadmanager-mcp)
# Rust's target and the processor's name in the release files (as macOS calls it), with ':'.
targets=(aarch64-apple-darwin:arm64 x86_64-apple-darwin:x86_64)
case "${MDM_MACOS_ARCH:-}" in
  "") ;;
  arm64) targets=(aarch64-apple-darwin:arm64) ;;
  x86_64) targets=(x86_64-apple-darwin:x86_64) ;;
  *) echo "MDM_MACOS_ARCH: arm64 or x86_64, not ${MDM_MACOS_ARCH}" >&2; exit 1 ;;
esac

if [ "${1:-}" != "--no-build" ]; then
  for pair in "${targets[@]}"; do
    t="${pair%%:*}"
    rustup target add "$t"
    # The build machine's paths out of the programs (#25), as build-linux.sh does.
    CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"$'\x1f'"--remap-path-prefix=$root=ddm" \
      cargo build --release --target "$t" -p mdm-app -p mdm-nmhost -p mdm-cli -p mdm-mcp
  done
fi
pwsh -NoProfile -File "$root/tools/extension/pack.ps1"
sign="${MDM_MACOS_IDENTITY:--}"
# A real identity also gets the hardened runtime (notarization needs it).
sign_opts=()
[ "$sign" = "-" ] || sign_opts=(--options runtime --timestamp)

mkdir -p "$dist"
stage="$dist/stage-macos"
rm -rf "$stage"
mkdir -p "$stage"

# The icon: every size macOS asks for, from the 1024 px artwork on macOS's icon grid (the tile
# 824 px of 1024, as the Dock's other icons; tools/icon/build_icon.py, comet_logo.py).
icon="$root/art/Dannex Download Manager (macOS).png"
set_dir="$stage/AppIcon.iconset"
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z "$s" "$s" "$icon" --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z "$d" "$d" "$icon" --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$stage/AppIcon.icns"

dmgs=()
for pair in "${targets[@]}"; do
  t="${pair%%:*}"
  arch="${pair##*:}"
  name="DannexDownloadManager-$version-macos-$arch-experimental"
  app="$stage/$arch/dmg/Dannex Download Manager.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

  # Crash reports: the release's symbols for this processor (the -symbols zip, one per .dmg) from
  # the programs' debug info, which stays in the build's object files until dsymutil gathers it.
  syms=()
  for p in "${programs[@]}"; do
    dsymutil "$root/target/$t/release/$p" -o "$stage/$arch/dsym/$p.dSYM"
    syms+=("$stage/$arch/dsym/$p.dSYM")
  done
  python3 "$root/tools/installer/symbols.py" "macos-$arch" "$version" "$dist" "${syms[@]}"
  # Then the programs without their debug map and local symbols (the UUID that matches them to
  # the symbols stays).
  for p in "${programs[@]}"; do
    cp "$root/target/$t/release/$p" "$app/Contents/MacOS/$p"
    strip -S -x "$app/Contents/MacOS/$p"
  done
  cp -r "$root/target/extension/chromium" "$app/Contents/Resources/extension-chromium"
  cp "$root/target/extension/ddm-firefox.xpi" "$root/LICENSE" "$root/ATTRIBUTION.md" "$app/Contents/Resources/"
  cp "$stage/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"

  # A .torrent and a magnet or eD2k link reach DDM as Apple events (crates/app/src/unix/
  # open_events.rs, which names the same types). "Alternate": listed under Open With, the default
  # only when the person asks (Torrent settings).
  cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Dannex Download Manager</string>
  <key>CFBundleDisplayName</key><string>Dannex Download Manager</string>
  <key>CFBundleIdentifier</key><string>io.github.riskraptor.dannexdownloadmanager</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>dannexdownloadmanager</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Dannex Download Manager looks for your paired phone and your other computers with it on your home network, and for devices that share a download with you.</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Torrent file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>org.bittorrent.torrent</string></array>
    </dict>
  </array>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Magnet link</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>CFBundleURLSchemes</key><array><string>magnet</string></array>
    </dict>
    <dict>
      <key>CFBundleURLName</key><string>eD2k link</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>CFBundleURLSchemes</key><array><string>ed2k</string></array>
    </dict>
  </array>
  <key>UTImportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeIdentifier</key><string>org.bittorrent.torrent</string>
      <key>UTTypeDescription</key><string>Torrent file</string>
      <key>UTTypeConformsTo</key><array><string>public.data</string></array>
      <key>UTTypeTagSpecification</key>
      <dict>
        <key>public.filename-extension</key><array><string>torrent</string></array>
        <key>public.mime-type</key><array><string>application/x-bittorrent</string></array>
      </dict>
    </dict>
  </array>
</dict>
</plist>
EOF
  # The Safari extension (it carries its own copy of the helper, signed for its sandbox).
  "$root/tools/safari/build-appex.sh" "$app" "$arch-apple-macos14.0" "$root/target/extension/safari" \
    "$app/Contents/MacOS/dannexdownloadmanager-nmhost" "$version" "$sign"
  # The helper programs, then the app, which signs its own program (not --deep: that would sign
  # the extension again, without the entitlements it was given). Signing the app's own program
  # alone asks for the others to be signed already, which Intel builds made on an Apple Silicon
  # Mac are not (the linker signs only its own processor's).
  for p in "${programs[@]}"; do
    [ "$p" = dannexdownloadmanager ] || codesign --force ${sign_opts[@]+"${sign_opts[@]}"} --sign "$sign" "$app/Contents/MacOS/$p"
  done
  codesign --force ${sign_opts[@]+"${sign_opts[@]}"} --sign "$sign" "$app"
  codesign --verify --strict --deep "$app"
  if [ -n "${MDM_NOTARY_PROFILE:-}" ]; then
    # Apple scans a zip of the app; the ticket is stapled to the app, so it also opens offline.
    ditto -c -k --keepParent "$app" "$stage/$arch/notarize.zip"
    xcrun notarytool submit "$stage/$arch/notarize.zip" --keychain-profile "$MDM_NOTARY_PROFILE" --wait
    xcrun stapler staple "$app"
    rm -f "$stage/$arch/notarize.zip"
  fi

  # The disk image: the app next to a link to Applications, to drag it there. LZMA (ULMO, macOS
  # 10.15 and later; the app needs 11) packs it tighter than zlib (UDZO).
  ln -s /Applications "$stage/$arch/dmg/Applications"
  rm -f "$dist/$name.dmg"
  hdiutil create -volname "Dannex Download Manager" -srcfolder "$stage/$arch/dmg" -ov -format ULMO \
    "$dist/$name.dmg"
  if [ -n "${MDM_NOTARY_PROFILE:-}" ]; then
    codesign --force --sign "$sign" --timestamp "$dist/$name.dmg"
    xcrun notarytool submit "$dist/$name.dmg" --keychain-profile "$MDM_NOTARY_PROFILE" --wait
    xcrun stapler staple "$dist/$name.dmg"
  fi
  dmgs+=("$name.dmg")
done

rm -rf "$stage"
(cd "$dist" && shasum -a 256 "${dmgs[@]}" > SHA256SUMS-macos.txt)
ls -l "$dist"
