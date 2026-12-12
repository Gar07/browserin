#!/usr/bin/env bash
set -euo pipefail

version=${1:?Pass the Browserin release version}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ ]]
case "${2:-official}" in
  official)
    package=browserin
    app_name=Browserin
    bundle_id=com.browserin.browser
    website=https://github.com/insansimple/browserin
    ;;
  preview)
    package=browserin-preview
    app_name='Browserin Preview'
    bundle_id=com.gar07.browserin.preview
    website=https://github.com/Gar07/browserin
    ;;
  *) printf 'Unknown package channel: %s\n' "$2" >&2; exit 1 ;;
esac
binary=target/release/browserin-webkit
test -x "$binary"
actual_version=$("$binary" --version)
if [[ "$actual_version" != "$version" ]]; then
  printf 'Browserin binary version %s does not match package version %s\n' "$actual_version" "$version" >&2
  exit 1
fi
mkdir -p dist

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    root="$(mktemp -d)"
    output="$PWD/dist/Browserin-linux-x64.deb"
    trap 'rm -rf -- "$root"' EXIT
    install -Dm755 "$binary" "$root/usr/bin/$package"
    install -Dm644 assets/icon.png "$root/usr/share/icons/hicolor/256x256/apps/$package.png"
    install -d "$root/usr/share/applications"
    sed -e "s/^Name=Browserin$/Name=$app_name/" \
        -e "s/^Exec=browserin /Exec=$package /" \
        -e "s/^Icon=browserin$/Icon=$package/" \
        packaging/unix/browserin.desktop > "$root/usr/share/applications/$package.desktop"
    install -Dm644 LICENSE "$root/usr/share/doc/$package/copyright"
    install -Dm644 THIRD_PARTY_NOTICES.md "$root/usr/share/doc/$package/third-party-notices.md"
    mkdir -p "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<EOF
Package: $package
Version: ${version/-rc./~rc.}
Section: web
Priority: optional
Architecture: amd64
Maintainer: Browserin contributors <https://github.com/insansimple/browserin>
Depends: libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0
Recommends: libsecret-tools
Homepage: $website
Description: Browserin multi-profile web browser
 Browserin uses the system WebKitGTK runtime for isolated regular and ephemeral tabs.
EOF
    dpkg-deb --root-owner-group --build "$root" "$output"
    ;;
  Darwin-arm64)
    root="$(mktemp -d)"
    trap 'rm -rf -- "$root"' EXIT
    app="$root/$app_name.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    install -m755 "$binary" "$app/Contents/MacOS/Browserin"
    install -m644 LICENSE "$app/Contents/Resources/LICENSE"
    install -m644 THIRD_PARTY_NOTICES.md "$app/Contents/Resources/THIRD_PARTY_NOTICES.md"
    mkdir -p "$root/Browserin.iconset"
    for size in 16 32 128 256 512; do
      sips -z "$size" "$size" assets/icon.png --out "$root/Browserin.iconset/icon_${size}x${size}.png" >/dev/null
      sips -z "$((size * 2))" "$((size * 2))" assets/icon.png --out "$root/Browserin.iconset/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$root/Browserin.iconset" -o "$app/Contents/Resources/Browserin.icns"
    rm -r -- "$root/Browserin.iconset"
    cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Browserin</string>
<key>CFBundleIdentifier</key><string>$bundle_id</string>
<key>CFBundleName</key><string>$app_name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>Browserin.icns</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
    plutil -lint "$app/Contents/Info.plist"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ln -s /Applications "$root/Applications"
    hdiutil create -volname "$app_name" -srcfolder "$root" -format UDZO -ov dist/Browserin-macos-arm64.dmg
    ;;
  *) printf 'Unsupported packaging host\n' >&2; exit 1 ;;
esac
