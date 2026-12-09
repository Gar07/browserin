"""Open the installed browser and verify its live site WebView on loopback."""

import os
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Page(BaseHTTPRequestHandler):
    report = threading.Event()
    isolated = False

    def do_GET(self):
        if self.path == "/":
            content = b"""<!doctype html><title>Browserin package smoke</title>
                <script>fetch('/report?ipc=' + typeof window.ipc)</script>"""
        else:
            content = b"ok"
            if self.path.startswith("/report?"):
                Page.isolated = self.path == "/report?ipc=undefined"
                Page.report.set()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)


def main():
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="browserin-package-") as data, ThreadingHTTPServer(
        ("127.0.0.1", 0), Page
    ) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        environment = {**os.environ, "XDG_DATA_HOME": data}
        if os.name == "nt":
            environment.update(APPDATA=str(Path(data) / "roaming"), LOCALAPPDATA=str(Path(data) / "local"))
        with subprocess.Popen(
            [binary, f"http://127.0.0.1:{server.server_port}/"],
            env=environment,
        ) as app:
            try:
                if not Page.report.wait(25):
                    raise RuntimeError(f"WebView did not run the fixture, exit status {app.poll()}")
                if not Page.isolated:
                    raise RuntimeError("The site WebView exposed the Browserin IPC object")
                print("Installed Browserin rendered and ran the loopback page without a host bridge", flush=True)
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        app.kill()
                server.shutdown()


if __name__ == "__main__":
    main()
