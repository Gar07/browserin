"""Verify clean install, v1.1.x -> v2 migration with rollback preservation, upgrade, and uninstall."""

import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile


LEGACY_APP_ID = "com.browserin.browser"
CEF_DATA_ID = "com.browserin.browser.cef-preview"


def run(*args, env=None, timeout=300):
    print("Running", *args, flush=True)
    try:
        return subprocess.run(args, check=True, env=env, text=True, capture_output=True, timeout=timeout)
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        print(exc.stdout, file=sys.stderr)
        print(exc.stderr, file=sys.stderr)
        raise


def seed_legacy_v1_data(local_base: Path, roaming_base: Path) -> None:
    """Seed representative v1.1.x data (including WebView2 profile layout and vault)."""
    roaming_dir = roaming_base / LEGACY_APP_ID
    local_dir = local_base / LEGACY_APP_ID
    (roaming_dir / "history").mkdir(parents=True, exist_ok=True)
    (roaming_dir / "passwords").mkdir(parents=True, exist_ok=True)
    eb_default = local_dir / "profiles" / "qa-role-1" / "EBWebView" / "Default"
    eb_default.mkdir(parents=True, exist_ok=True)

    (roaming_dir / "profiles.json").write_text(
        json.dumps(
            [
                {
                    "id": "qa-role-1",
                    "name": "QA Role",
                    "color": "#2563EB",
                    "is_default": True,
                    "last_used_at": 1700000000,
                    "created_at": 1700000000,
                    "proxy_mode": "Direct",
                    "proxy_address": None,
                    "default_url": None,
                    "dns_mode": "System",
                    "dns_template": None,
                }
            ]
        ),
        encoding="utf-8",
    )
    (roaming_dir / "preferences.json").write_text('{"language":"id"}', encoding="utf-8")
    (roaming_dir / "bookmarks.json").write_text('[{"title":"QA Docs"}]', encoding="utf-8")
    (roaming_dir / "history" / "qa-role-1.json").write_text("[]", encoding="utf-8")
    (roaming_dir / "passwords" / "qa-role-1.vault").write_text("legacy-vault-blob", encoding="utf-8")
    (eb_default / "Cookies").write_text("cookie-sqlite-fixture", encoding="utf-8")
    (local_dir / "profiles" / "qa-role-1" / "EBWebView" / "LOCK").write_text("lock", encoding="utf-8")


def verify_migration_and_rollback(binary: Path, expected_version: str) -> None:
    """Verify --version, --migrate-check (with backup + intact v1 data), and --shell-smoke/--smoke-test."""
    if os.name == "nt":
        size = binary.stat().st_size
        print(f"Windows executable: {size:,} bytes (excluding the bundled CEF runtime)")
        if size >= 10_000_000:
            raise RuntimeError("Windows executable must be smaller than 10 MB")
    ver = run(str(binary), "--version").stdout.strip()
    if ver != expected_version:
        raise RuntimeError(f"Expected version {expected_version}, got {ver}")

    with tempfile.TemporaryDirectory(prefix="browserin-mig-qa-") as tmp:
        tmp_path = Path(tmp)
        local_base = tmp_path / "local"
        roaming_base = tmp_path / "roaming" if os.name == "nt" else local_base
        seed_legacy_v1_data(local_base, roaming_base)

        env = os.environ.copy()
        if os.name == "nt":
            env["LOCALAPPDATA"] = str(local_base)
            env["APPDATA"] = str(roaming_base)
        elif sys.platform == "darwin":
            home_dir = tmp_path / "mac_home"
            app_sup = home_dir / "Library" / "Application Support"
            app_sup.mkdir(parents=True, exist_ok=True)
            shutil.move(str(local_base / LEGACY_APP_ID), str(app_sup / LEGACY_APP_ID))
            local_base = app_sup
            roaming_base = app_sup
            env["HOME"] = str(home_dir)
        else:
            env["XDG_DATA_HOME"] = str(local_base)

        mig_out = run(str(binary), "--migrate-check", env=env).stdout.strip()
        report = json.loads(mig_out)
        if report.get("status") != "migrated":
            raise RuntimeError(f"Unexpected migration report: {report}")

        cef_root = local_base / CEF_DATA_ID
        if not (cef_root / "profiles.json").is_file():
            raise RuntimeError("Migrated profiles.json missing")
        if not (cef_root / "vault" / "qa-role-1.vault").is_file():
            raise RuntimeError("Migrated vault missing")
        if not (cef_root / "profiles" / "qa-role-1" / "Default" / "Cookies").is_file():
            raise RuntimeError("Migrated Chromium cookie store missing")
        if (cef_root / "profiles" / "qa-role-1" / "LOCK").exists():
            raise RuntimeError("Transient LOCK file was copied into CEF profile")
        if not (cef_root / "backups" / "v1-pre-cef" / "profiles.json").is_file():
            raise RuntimeError("Pre-migration rollback backup missing")
        # Legacy v1.1.x root must stay untouched for rollback.
        if not (roaming_base / LEGACY_APP_ID / "profiles.json").is_file():
            raise RuntimeError("Legacy v1.1.x data was modified during migration")

        # Second invocation must be idempotent.
        second = json.loads(run(str(binary), "--migrate-check", env=env).stdout.strip())
        if second.get("status") != "already_initialized":
            raise RuntimeError(f"Migration was not idempotent: {second}")


def run_smoke_flags(binary: Path, *, isolation=False) -> None:
    prefix = ["xvfb-run", "-a"] if sys.platform == "linux" and not os.environ.get("DISPLAY") else []
    load = run(*prefix, str(binary), "--smoke-test", timeout=90)
    if "SMOKE_LOAD_END" not in load.stdout.splitlines():
        raise RuntimeError("Missing main frame load result")
    shell = run(*prefix, str(binary), "--shell-smoke", timeout=90)
    if not any(line.startswith("SHELL_SMOKE_OK: rendered_tabs=1 top=") for line in shell.stdout.splitlines()):
        raise RuntimeError("Missing rendered shell tab or layout result")
    print(shell.stdout.strip())
    if isolation:
        probe = run(*prefix, str(binary), "--isolation-probe", timeout=150)
        if "ISOLATION_PROBE_OK: profiles=2 ephemeral=2 popup_inherited=true restart_persisted=true" not in probe.stdout:
            raise RuntimeError("Missing isolation probe result")
        print(probe.stdout.strip())


def verify_mac_helpers(app: Path) -> None:
    contents = app / "Contents"
    sandbox = contents / "Frameworks/Chromium Embedded Framework.framework/Libraries/libcef_sandbox.dylib"
    if not sandbox.is_file():
        raise RuntimeError("Missing CEF helper sandbox library")
    identifiers = {plistlib.loads((contents / "Info.plist").read_bytes())["CFBundleIdentifier"]}
    helpers = list((contents / "Frameworks").glob("Browserin Helper*.app"))
    for name in ("Browserin Helper.app", "Browserin Helper (Renderer).app", "Browserin Helper (GPU).app"):
        if contents / "Frameworks" / name not in helpers:
            raise RuntimeError(f"Missing CEF helper: {name}")
    for helper in helpers:
        info = plistlib.loads((helper / "Contents/Info.plist").read_bytes())
        identifier = info["CFBundleIdentifier"]
        if not identifier or identifier in identifiers:
            raise RuntimeError(f"Missing or duplicate bundle identifier for {helper.name}")
        identifiers.add(identifier)


class PackageHost:
    def __init__(self, temp_root: Path):
        self.temp_root = temp_root
        if sys.platform == "linux":
            self.binary = Path("/usr/bin/browserin")
            self.notices = Path("/usr/share/doc/browserin")
        elif sys.platform == "darwin":
            self.app = temp_root / "Browserin.app"
            self.binary = self.app / "Contents/MacOS/Browserin"
            self.notices = self.app / "Contents/Resources"
        elif os.name == "nt":
            self.install_dir = temp_root / "install"
            self.binary = self.install_dir / "browserin-cef.exe"
            self.notices = self.install_dir
        else:
            raise RuntimeError(f"Unsupported OS: {sys.platform}")

    def install(self, package: Path) -> None:
        if sys.platform == "linux":
            # APT treats bare relative paths as repository package names.
            run("sudo", "apt-get", "install", "-y", "--reinstall", str(package.resolve(strict=True)))
        elif sys.platform == "darwin":
            mount = self.temp_root / "mount"
            mount.mkdir(exist_ok=True)
            run("hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", str(mount), str(package))
            try:
                if self.app.exists():
                    shutil.rmtree(self.app)
                run("ditto", str(mount / "Browserin.app"), str(self.app))
                run("codesign", "--verify", "--strict", "--deep", str(self.app))
                verify_mac_helpers(self.app)
            finally:
                run("hdiutil", "detach", str(mount))
        else:
            run(
                str(package),
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/NOICONS",
                f"/DIR={self.install_dir}",
            )
        if not self.binary.is_file():
            raise RuntimeError(f"Installed executable missing at {self.binary}")

    def verify_notices(self) -> None:
        root = Path(__file__).resolve().parents[3]
        for source in ("LICENSE", "NOTICE"):
            name = "copyright" if sys.platform == "linux" and source == "LICENSE" else source
            if (self.notices / name).read_text(encoding="utf-8") != (root / source).read_text(encoding="utf-8"):
                raise RuntimeError(f"Installed {source} does not match the release source")

    def uninstall(self) -> None:
        if sys.platform == "linux" and self.binary.exists():
            run("sudo", "dpkg", "-r", "browserin")
        elif sys.platform == "darwin" and self.app.exists():
            shutil.rmtree(self.app)
        elif os.name == "nt" and self.binary.exists():
            for uninst in sorted(self.install_dir.glob("unins*.exe")):
                run(str(uninst), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
                break
        if self.binary.exists():
            raise RuntimeError(f"Uninstall failed; binary remains at {self.binary}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("package", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--bundle", action="store_true", help="Test the unpacked executable without installing")
    args = parser.parse_args()

    if args.bundle:
        binary = args.package.resolve(strict=True)
        if run(str(binary), "--version").stdout.strip() != args.version:
            raise RuntimeError("Bundle version mismatch")
        run_smoke_flags(binary, isolation=True)
        return

    with tempfile.TemporaryDirectory(prefix="browserin-cef-lifecycle-") as tmp:
        host = PackageHost(Path(tmp))
        # 1. Clean install & functional + migration verification
        host.install(args.package)
        try:
            host.verify_notices()
            verify_migration_and_rollback(host.binary, args.version)
            run_smoke_flags(host.binary, isolation=sys.platform == "linux")
            # 2. In-place upgrade / re-install check
            host.install(args.package)
            host.verify_notices()
            verify_migration_and_rollback(host.binary, args.version)
            run_smoke_flags(host.binary, isolation=True)
        finally:
            # 3. Clean uninstall
            host.uninstall()


if __name__ == "__main__":
    main()
