"""Verify a WebKit content rule, exception, and per-view scope on loopback."""

from collections import Counter
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import subprocess
import sys
import tempfile
import threading
from urllib.parse import parse_qs, urlsplit


CASES = {"control", "blocked", "bypass"}


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        case = url.path.strip("/")
        if case in CASES:
            content_type = "text/html; charset=utf-8"
            body = f"""<!doctype html><title>WebKit filter fixture</title>
                <script>
                const args = new URLSearchParams({{case: {json.dumps(case)}}});
                if (args.get('case') === 'control') {{
                    document.cookie = 'filter-probe=shared; Path=/; SameSite=Lax';
                    localStorage.setItem('filter-probe', 'shared');
                }}
                const session = localStorage.getItem('filter-probe') === 'shared' &&
                    document.cookie.includes('filter-probe=shared');
                fetch('/tracker?' + args).then(response => response.ok, () => false).then(loaded =>
                    fetch('/result?' + args + '&loaded=' + loaded + '&bridge=' + typeof window.ipc + '&session=' + session)
                ).then(() => {{ document.title = 'Browserin filter case complete'; }});
                </script>"""
        else:
            content_type = "text/plain; charset=utf-8"
            args = parse_qs(url.query)
            case = args.get("case", [""])[0]
            if case not in CASES or url.path not in {"/tracker", "/result"}:
                self.send_error(404)
                return
            with self.server.lock:
                if url.path == "/tracker":
                    self.server.tracker_hits[case] += 1
                else:
                    self.server.results[case] = (args.get("loaded"), args.get("bridge"), args.get("session"))
            body = "ok"
        encoded = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def log_message(self, *_):
        pass


def main():
    with (
        tempfile.TemporaryDirectory(prefix="browserin-content-filter-") as data,
        ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server,
    ):
        server.lock = threading.Lock()
        server.tracker_hits = Counter()
        server.results = {}
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            subprocess.run([sys.argv[1], str(server.server_port), data], check=True, timeout=55)
            with server.lock:
                hits = dict(server.tracker_hits)
                results = dict(server.results)
            print(f"Tracker HTTP requests: {hits}. WebView results: {results}")
            if hits != {"control": 1, "bypass": 1} or results != {
                "control": (["true"], ["undefined"], ["true"]),
                "blocked": (["false"], ["undefined"], ["true"]),
                "bypass": (["true"], ["undefined"], ["true"]),
            }:
                raise RuntimeError("The block, exception, or isolation behaved unexpectedly")
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
