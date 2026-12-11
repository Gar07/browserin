"""Verify clean install, upgrade and rollback with a real profile on loopback."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from smoke import stop


APP_ID = "com.gar07.browserin.preview"
MARKER = "browserin-lifecycle-fixture"


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/report?"):
            self.server.report_ok = self.path == "/report?saved=true&isolated=true"
            self.server.report.set()
            body = "ok"
        else:
            seed = self.path == "/seed"
            assignment = f'localStorage.setItem("qa", "{MARKER}");' if seed else ""
            body = f"""<!doctype html><title>Browserin package lifecycle</title>
            <script>
                {assignment}
                const saved = localStorage.getItem('qa') === '{MARKER}' &&
                    document.cookie.includes('qa={MARKER}');
                fetch('/report?saved=' + saved + '&isolated=' + (typeof window.ipc === 'undefined'));
            </script>"""
        encoded = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        if self.path == "/seed":
            self.send_header("Set-Cookie", f"qa={MARKER}; Max-Age=3600; Path=/; SameSite=Lax")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)


def run(*args):
    subprocess.run(args, check=True)


class InstalledBrowser:
    def __init__(self, root, *, preview=True):
        self.root = root
        self.name = "Browserin Preview" if preview else "Browserin"
        self.package_name = "browserin-preview" if preview else "browserin"
        self.app_id = APP_ID if preview else "com.browserin.browser"
        self.registry_key = "Gar07BrowserinPreview" if preview else "Browserin"
        self.program_id = "Gar07BrowserinPreviewHTML" if preview else "BrowserinHTML"
        if sys.platform == "linux":
            self.binary = Path("/usr/bin") / self.package_name
        elif sys.platform == "darwin":
            self.app = root / f"{self.name}.app"
            self.binary = self.app / "Contents/MacOS/Browserin"
        elif os.name == "nt":
            self.binary = root / "install/browserin.exe"
        else:
            raise RuntimeError("Unsupported packaging host")

    def assert_clear(self):
        if self.binary.exists():
            raise RuntimeError(f"{self.name} is already installed in the test environment")
        if os.name == "nt":
            import winreg

            for key in (f"Software\\{self.registry_key}", f"Software\\Classes\\{self.program_id}"):
                try:
                    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key):
                        raise RuntimeError(f"{self.name} is already registered in this user session")
                except FileNotFoundError:
                    pass

    def install(self, package):
        if sys.platform == "linux":
            name = subprocess.check_output(["dpkg-deb", "-f", package, "Package"], text=True).strip()
            if name != self.package_name:
                raise RuntimeError(f"Unexpected package identity {name}")
            run("sudo", "apt-get", "install", "-y", "--allow-downgrades", str(package))
        elif sys.platform == "darwin":
            mount = self.root / "mount"
            mount.mkdir(exist_ok=True)
            run("hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", str(mount), str(package))
            try:
                source = mount / self.app.name
                info = source / "Contents/Info.plist"
                bundle_id = subprocess.check_output(["plutil", "-extract", "CFBundleIdentifier", "raw", info], text=True).strip()
                if bundle_id != self.app_id:
                    raise RuntimeError(f"Unexpected bundle identity {bundle_id}")
                self.uninstall()
                run("ditto", str(source), str(self.app))
                run("codesign", "--verify", "--strict", str(self.app))
            finally:
                run("hdiutil", "detach", str(mount))
        else:
            run(str(package), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOICONS", f"/DIR={self.binary.parent}")
            portable = package.with_name("Browserin-win-x64.exe")
            if hashlib.sha256(self.binary.read_bytes()).digest() != hashlib.sha256(portable.read_bytes()).digest():
                raise RuntimeError("Installer binary differs from its portable executable")
        if not self.binary.is_file():
            raise RuntimeError("Package did not install the expected executable")

    def uninstall(self):
        if sys.platform == "linux" and self.binary.exists():
            run("sudo", "dpkg", "-r", self.package_name)
        elif sys.platform == "darwin" and self.app.exists():
            shutil.rmtree(self.app)
        elif os.name == "nt" and self.binary.exists():
            uninstallers = [
                exe for exe in self.binary.parent.glob("unins*.exe")
                if exe.with_suffix(".dat").is_file()
            ]
            uninstaller = max(uninstallers, key=lambda exe: exe.stat().st_mtime_ns)
            run(str(uninstaller), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
        if self.binary.exists():
            raise RuntimeError(f"{self.name} executable survived uninstall")


def environment(root, app_id):
    data = root / "data"
    home = root / "home"
    env = {**os.environ, "XDG_DATA_HOME": str(data), "HOME": str(home)}
    if os.name == "nt":
        roaming = data / "roaming" / app_id
        local = data / "local" / app_id
        profile = "663aa5d5-0593-4c2b-92fb-475ad4dca743"
        roaming.mkdir(parents=True)
        (local / "profiles" / profile).mkdir(parents=True)
        (roaming / "profiles.json").write_text(json.dumps([
            {"id": profile, "name": "QA", "color": "#3168CA", "isDefault": True},
        ]), encoding="utf-8")
        env.update(APPDATA=str(roaming.parent), LOCALAPPDATA=str(local.parent))
    else:
        home.mkdir(parents=True)
    return env


def check_site(binary, server, env, stage):
    server.report.clear()
    server.report_ok = False
    url = f"http://127.0.0.1:{server.server_port}/{stage}"
    with subprocess.Popen([str(binary), url], env=env) as app:
        try:
            if not server.report.wait(45) or not server.report_ok:
                raise RuntimeError(f"Profile persistence or bridge isolation check failed at {stage}")
            time.sleep(2)
        finally:
            stop(app)
    print(f"{stage}: confirmed cookie, local storage and isolated site view", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--official", action="store_true", help="Test two official-channel packages")
    args = parser.parse_args()
    baseline = args.baseline.resolve(strict=True)
    candidate = args.candidate.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="browserin-lifecycle-", ignore_cleanup_errors=True) as temporary:
        root = Path(temporary).resolve()
        browser = InstalledBrowser(root, preview=not args.official)
        browser.assert_clear()
        env = environment(root, browser.app_id)
        with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
            server.report = threading.Event()
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                browser.install(baseline)
                check_site(browser.binary, server, env, "seed")
                browser.install(candidate)
                check_site(browser.binary, server, env, "upgrade")
                browser.uninstall()
                browser.install(baseline)
                check_site(browser.binary, server, env, "rollback")
            finally:
                try:
                    browser.uninstall()
                finally:
                    server.shutdown()


if __name__ == "__main__":
    main()
