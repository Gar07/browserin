"""Exercise the installed WebKit browser with tracker requests on loopback."""

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
from urllib.parse import parse_qs, urlsplit

from smoke import stop


PAGE = "page.browserin.test"
TRACKER = "loopback.popmyads.net"
LOOKALIKE = "loopback.popmyads.net.not-browserin.test"


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        host = self.headers["Host"].split(":")[0]
        with self.server.lock:
            self.server.requests.append((host, url.path))
        content_type = "text/plain"
        if url.path == "/" and host == PAGE:
            content_type = "text/html"
            args = json.dumps([
                f"{self.server.scheme}://{host}:{self.server.server_port}/script"
                for host in (TRACKER, LOOKALIKE)
            ])
            body = f"""<!doctype html><title>Browserin content-filter fixture</title>
              <script>
              Promise.all({args}.map(src => new Promise(resolve => {{
                const script = document.createElement('script');
                script.src = src;
                script.onload = () => resolve(true);
                script.onerror = () => resolve(false);
                document.head.append(script);
              }}))).then(([tracker, lookalike]) => fetch('/result?' + new URLSearchParams({{
                tracker, lookalike, ipc: typeof window.ipc
              }})));
              </script>"""
        elif url.path == "/script" and host in (TRACKER, LOOKALIKE):
            with self.server.lock:
                self.server.hits.append(host)
            content_type = "application/javascript"
            body = "/* Browserin loopback fixture */"
        elif url.path == "/result" and host == PAGE:
            self.server.result = parse_qs(url.query)
            self.server.done.set()
            body = "ok"
        else:
            self.send_error(404)
            return

        data = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--cert", type=Path)
    parser.add_argument("--key", type=Path)
    args = parser.parse_args()
    if bool(args.cert) != bool(args.key):
        parser.error("--cert and --key are required together")
    binary = str(args.binary.resolve(strict=True))
    app_id = os.environ["BROWSERIN_BUNDLE_ID"]
    for host in (PAGE, TRACKER, LOOKALIKE):
        addresses = {info[4][0] for info in socket.getaddrinfo(host, 80, type=socket.SOCK_STREAM)}
        if addresses != {"127.0.0.1"}:
            raise RuntimeError(f"Expected a loopback-only fixture address for {host}: {addresses}")

    with (
        tempfile.TemporaryDirectory(prefix="browserin-filter-") as data,
        ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server,
    ):
        home = Path(data)
        root = home if sys.platform == "linux" else home / "Library" / "Application Support"
        prefs = root / app_id / "preferences.json"
        env = {**os.environ, "HOME": data, "XDG_DATA_HOME": data, "XDG_CONFIG_HOME": data}
        server.scheme = "http"
        if args.cert:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(args.cert, args.key)
            server.socket = context.wrap_socket(server.socket, server_side=True)
            server.scheme = "https"
        server.done = threading.Event()
        server.lock = threading.Lock()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for excepted in (False, True):
                if excepted:
                    prefs.parent.mkdir(parents=True, exist_ok=True)
                    prefs.write_text(
                        json.dumps({"theme": "system", "adblock": {"whitelist": ["browserin.test"]}}),
                        encoding="utf-8",
                    )
                server.done.clear()
                server.hits = []
                server.requests = []
                server.result = {}
                url = f"{server.scheme}://{PAGE}:{server.server_port}/"
                with subprocess.Popen([binary, url], env=env) as app:
                    try:
                        if not server.done.wait(45):
                            with server.lock:
                                requests = list(server.requests)
                            raise RuntimeError(
                                f"No filter result from the installed app; exit status {app.poll()}, "
                                f"fixture requests: {requests}"
                            )
                        with server.lock:
                            hits = sorted(server.hits)
                        expected = sorted([TRACKER, LOOKALIKE] if excepted else [LOOKALIKE])
                        if hits != expected or server.result != {
                            "tracker": [str(excepted).lower()], "lookalike": ["true"], "ipc": ["undefined"],
                        }:
                            raise RuntimeError(f"Site exception={excepted}, requests={hits}, WebView={server.result}")
                        print(f"Site exception={excepted}: {hits}, WebView={server.result}", flush=True)
                    finally:
                        stop(app)
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
