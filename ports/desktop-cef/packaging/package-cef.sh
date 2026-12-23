#!/usr/bin/env bash
set -euo pipefail

# Package bundled CEF build into Linux (.deb) or macOS (.dmg).
# Expects working directory: app/ports/desktop-cef, with `dist/` populated by `bundle-app`.

version=${1:?Pass the Browserin release version}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ ]]

package="browserin-lab"
app_name="Browserin Lab"
website="https://github.com/Gar07/browserin"
repo_root="$(cd ../.. && pwd)"
bundle_dir="$PWD/dist"
out_dir="$PWD/dist-packages"
mkdir -p "$out_dir"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    bin="$bundle_dir/browserin-cef"
    test -x "$bin"
    actual_version="$("$bin" --version)"
    if [[ "$actual_version" != "$version" ]]; then
      printf 'Binary version %s does not match requested %s\n' "$actual_version" "$version" >&2
      exit 1
    fi

    root="$(mktemp -d)"
    trap 'rm -rf -- "$root"' EXIT

    install -d "$root/opt/$package" "$root/usr/bin" "$root/usr/share/applications"
    cp -a "$bundle_dir"/. "$root/opt/$package/"
    chmod 755 "$root/opt/$package/browserin-cef"

    cat > "$root/usr/bin/$package" <<'EOF'
#!/usr/bin/env sh
export LD_LIBRARY_PATH="/opt/browserin-lab${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /opt/browserin-lab/browserin-cef "$@"
EOF
    chmod 755 "$root/usr/bin/$package"

    install -Dm644 "$repo_root/assets/icon.png" "$root/usr/share/icons/hicolor/256x256/apps/$package.png"
    sed -e "s/^Name=Browserin$/Name=$app_name/" \
        -e "s/^Exec=browserin /Exec=$package /" \
        -e "s/^Icon=browserin$/Icon=$package/" \
        "$repo_root/packaging/unix/browserin.desktop" > "$root/usr/share/applications/$package.desktop"
    install -Dm644 "$repo_root/LICENSE" "$root/usr/share/doc/$package/copyright"
    install -Dm644 "$repo_root/NOTICE" "$root/usr/share/doc/$package/NOTICE"
    install -Dm644 "$repo_root/THIRD_PARTY_NOTICES.md" "$root/usr/share/doc/$package/third-party-notices.md"
    install -Dm644 "$repo_root/core/assets/easyprivacy/EASYPRIVACY-NOTICE.txt" "$root/usr/share/doc/$package/easyprivacy-notice.txt"

    mkdir -p "$root/DEBIAN"
    # AppArmor 4 restricts unprivileged user namespaces on Ubuntu 24.04.
    # Only the root-owned installed executable gets this permission.
    install -d "$root/usr/share/$package"
    cat > "$root/usr/share/$package/cef-userns" <<EOF
abi <abi/4.0>,
include <tunables/global>
profile $package-cef /opt/$package/browserin-cef flags=(unconfined) {
  userns,
  include if exists <local/$package-cef>
}
EOF
    for script in postinst prerm; do
      sed "s/@PACKAGE@/$package/g" "packaging/$script" > "$root/DEBIAN/$script"
      chmod 755 "$root/DEBIAN/$script"
    done
    cat > "$root/DEBIAN/control" <<EOF
Package: $package
Version: ${version/-rc./~rc.}
Section: web
Priority: optional
Architecture: amd64
Maintainer: Browserin contributors <$website>
Depends: libgtk-3-0t64 | libgtk-3-0, libnss3, libnspr4, libatk1.0-0t64 | libatk1.0-0, libatk-bridge2.0-0t64 | libatk-bridge2.0-0, libcups2t64 | libcups2, libdrm2, libxkbcommon0, libxcomposite1, libxdamage1, libxfixes3, libxrandr2, libgbm1, libpango-1.0-0, libcairo2, libasound2t64 | libasound2
Recommends: libsecret-tools, apparmor
Homepage: $website
Description: Browserin Lab multi-role web browser
 Isolated multi-profile browser for daily browsing and web testing.
EOF

    output="$out_dir/Browserin-linux-x64.deb"
    dpkg-deb --root-owner-group --build "$root" "$output"
    ;;

  Darwin-arm64)
    src_app="$bundle_dir/$app_name.app"
    test -d "$src_app"
    actual_version="$("$src_app/Contents/MacOS/$app_name" --version)"
    if [[ "$actual_version" != "$version" ]]; then
      printf 'Binary version %s does not match requested %s\n' "$actual_version" "$version" >&2
      exit 1
    fi

    root="$(mktemp -d)"
    trap 'rm -rf -- "$root"' EXIT
    app="$root/$app_name.app"
    ditto "$src_app" "$app"

    mkdir -p "$app/Contents/Resources"
    install -m644 "$repo_root/LICENSE" "$app/Contents/Resources/LICENSE"
    install -m644 "$repo_root/NOTICE" "$app/Contents/Resources/NOTICE"
    install -m644 "$repo_root/THIRD_PARTY_NOTICES.md" "$app/Contents/Resources/THIRD_PARTY_NOTICES.md"
    install -m644 "$repo_root/core/assets/easyprivacy/EASYPRIVACY-NOTICE.txt" "$app/Contents/Resources/EASYPRIVACY-NOTICE.txt"

    mkdir -p "$root/Browserin.iconset"
    for size in 16 32 128 256 512; do
      sips -z "$size" "$size" "$repo_root/assets/icon.png" --out "$root/Browserin.iconset/icon_${size}x${size}.png" >/dev/null
      sips -z "$((size * 2))" "$((size * 2))" "$repo_root/assets/icon.png" --out "$root/Browserin.iconset/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$root/Browserin.iconset" -o "$app/Contents/Resources/Browserin.icns"
    rm -rf -- "$root/Browserin.iconset"

    plist="$app/Contents/Info.plist"
    /usr/libexec/PlistBuddy -c "Set :CFBundleName $app_name" "$plist" || /usr/libexec/PlistBuddy -c "Add :CFBundleName string $app_name" "$plist"
    /usr/libexec/PlistBuddy -c "Set :CFBundleIconFile Browserin.icns" "$plist" || /usr/libexec/PlistBuddy -c "Add :CFBundleIconFile string Browserin.icns" "$plist"
    /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${version%%-*}" "$plist"
    /usr/libexec/PlistBuddy -c "Set :CFBundleVersion ${version%%-*}" "$plist"
    plutil -lint "$plist"

    # cef-rs copies the parent bundle ID into every helper. Give each process
    # its own identity, then seal nested code before signing the outer app.
    frameworks="$app/Contents/Frameworks"
    framework="$frameworks/Chromium Embedded Framework.framework"
    bundle_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")
    for helper in "$frameworks"/"$app_name Helper"*.app; do
      case "${helper##*/}" in
        "$app_name Helper.app") suffix=helper ;;
        "$app_name Helper (Renderer).app") suffix=helper.renderer ;;
        "$app_name Helper (GPU).app") suffix=helper.gpu ;;
        "$app_name Helper (Plugin).app") suffix=helper.plugin ;;
        "$app_name Helper (Alerts).app") suffix=helper.alerts ;;
        *) printf 'Unknown CEF helper: %s\n' "$helper" >&2; exit 1 ;;
      esac
      /usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_id.$suffix" "$helper/Contents/Info.plist"
      codesign --force --sign - "$helper"
    done
    for library in "$framework"/Libraries/*.dylib; do
      if [[ -f "$library" ]]; then codesign --force --sign - "$library"; fi
    done
    codesign --force --sign - "$framework"
    codesign --force --sign - "$app"
    codesign --verify --strict --deep "$app"

    # Test the same ad-hoc signature and helpers that will ship in this image.
    # Public distribution still requires Developer ID and notarization.
    python3 packaging/verify-lifecycle.py --bundle "$app/Contents/MacOS/$app_name" --version "$version"
    codesign --verify --strict --deep "$app"
    ln -s /Applications "$root/Applications"
    output="$out_dir/Browserin-macos-arm64.dmg"
    hdiutil create -volname "$app_name" -srcfolder "$root" -format UDZO -ov "$output"
    ;;

  *)
    printf 'Unsupported packaging host: %s-%s\n' "$(uname -s)" "$(uname -m)" >&2
    exit 1
    ;;
esac

printf 'Packaged %s\n' "$output"
