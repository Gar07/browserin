"""Check isolation between the official and fork applications installed side by side."""

import json
import os
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from lifecycle import InstalledBrowser
from smoke import stop


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        request = urlsplit(self.path)
        if request.path == "/report":
            fields = parse_qs(request.query, keep_blank_values=True)
            with self.server.updated:
                self.server.reports.append(fields)
                self.server.updated.notify_all()
            body = "ok"
        elif request.path in {"/preview", "/official", "/relaunch"}:
            stage = request.path[1:]
            marker = "preview" if stage == "preview" else "official"
            seed = stage != "relaunch"
            body = f"""<!doctype html><title>Browserin channels fixture</title><script>
                const key = "browserin-channel";
                const marker = {json.dumps(marker)};
                const prior = localStorage.getItem(key) || "";
                const priorCookie = document.cookie;
                if ({json.dumps(seed)}) {{
                    localStorage.setItem(key, marker);
                    document.cookie = key + "=" + marker + "; Path=/; SameSite=Lax; Max-Age=3600";
                }}
                function report() {{
                    fetch("/report?" + new URLSearchParams({{
                        stage: {json.dumps(stage)}, prior, priorCookie,
                        storage: localStorage.getItem(key) || "",
                        cookie: document.cookie, bridge: typeof window.ipc
                    }}));
                }}
                report();
                setInterval(report, 750);
                </script>"""
        else:
            self.send_error(404)
            return
        encoded = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)


def environment(root, apps):
    home = root / "home"
    data = root / "data"
    home.mkdir()
    env = {**os.environ, "HOME": str(home), "XDG_DATA_HOME": str(data)}
    if os.name == "nt":
        env.update(APPDATA=str(data / "roaming"), LOCALAPPDATA=str(data / "local"))
    # Use the same profile ID in both applications so a shared engine data directory cannot pass.
    profile = "663aa5d5-0593-4c2b-92fb-475ad4dca743"
    for app in apps:
        if os.name == "nt":
            app_data = data / "roaming" / app.app_id
            profile_root = data / "local" / app.app_id
        else:
            base = home / "Library/Application Support" if sys.platform == "darwin" else data
            app_data = profile_root = base / app.app_id
        (profile_root / "profiles" / profile).mkdir(parents=True)
        app_data.mkdir(parents=True, exist_ok=True)
        (app_data / "profiles.json").write_text(json.dumps([
            {"id": profile, "name": "Channel QA", "color": "#3168CA", "isDefault": True},
        ]), encoding="utf-8")
    return env


def check_report(server, stage, *, after=0):
    marker = "preview" if stage == "preview" else "official"
    cookie = f"browserin-channel={marker}"
    initial = marker if stage == "relaunch" else ""
    initial_cookie = cookie if stage == "relaunch" else ""
    with server.updated:
        def matching_report():
            return next((row for row in server.reports[after:] if row.get("stage") == [stage]), None)

        if not server.updated.wait_for(matching_report, timeout=50):
            raise RuntimeError(f"Missing Browserin {stage} report")
        actual = matching_report()
        expected = {
            "stage": [stage], "prior": [initial], "priorCookie": [initial_cookie],
            "storage": [marker], "cookie": [cookie], "bridge": ["undefined"],
        }
        if actual != expected:
            raise RuntimeError(f"{stage} had the wrong storage or host bridge: {actual}")
    print(f"{stage}: cookie, local storage, and site bridge match the channel", flush=True)


def main():
    preview_package, official_package = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="browserin-channel-", ignore_cleanup_errors=True) as directory:
        root = Path(directory).resolve()
        preview = InstalledBrowser(root / "preview")
        official = InstalledBrowser(root / "official", preview=False)
        for app in (preview, official):
            app.root.mkdir()
            app.assert_clear()
        env = environment(root, (preview, official))
        with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
            server.reports = []
            server.updated = threading.Condition()
            threading.Thread(target=server.serve_forever, daemon=True).start()
            origin = f"http://127.0.0.1:{server.server_port}"
            try:
                preview.install(preview_package)
                official.install(official_package)
                with subprocess.Popen([str(preview.binary), f"{origin}/preview"], env=env) as opened_preview:
                    try:
                        check_report(server, "preview")
                        with subprocess.Popen([str(official.binary), f"{origin}/official"], env=env) as opened_official:
                            try:
                                check_report(server, "official")
                                with server.updated:
                                    observed = len(server.reports)
                                check_report(server, "preview", after=observed)
                                if opened_preview.poll() is not None or opened_official.poll() is not None:
                                    raise RuntimeError("Both package channels must stay running")
                            finally:
                                stop(opened_official)
                    finally:
                        stop(opened_preview)
                preview.uninstall()
                with subprocess.Popen([str(official.binary), f"{origin}/relaunch"], env=env) as reopened:
                    try:
                        check_report(server, "relaunch")
                    finally:
                        stop(reopened)
            finally:
                try:
                    preview.uninstall()
                finally:
                    try:
                        official.uninstall()
                    finally:
                        server.shutdown()


if __name__ == "__main__":
    main()
