"""Serve one origin through two native WebView process lifetimes."""

import json
import subprocess
import sys
import tempfile
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

ROLES = {"regular-a", "regular-b", "temporary-a", "temporary-b"}
REPORTS = {}
LOCK = threading.Lock()


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        args = {key: values[0] for key, values in parse_qs(url.query).items()}
        role, phase = args.get("role"), args.get("phase")
        if role not in ROLES or phase not in {"seed", "reopen"}:
            self.send_error(404)
            return
        if url.path == "/report":
            with LOCK:
                REPORTS[(phase, role, args.get("stage"))] = (
                    args.get("stored", ""), self.headers.get("Cookie", "")
                )
            body = "ok"
        elif url.path == "/probe":
            body = self.probe(role, phase)
        elif url.path == "/popup":
            body = self.popup(role, phase)
        elif url.path == "/companion":
            body = self.script(role, phase, """
report("companion").then(() => { document.title = "Browserin companion complete"; });
""")
        else:
            self.send_error(404)
            return
        data = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass

    @staticmethod
    def script(role, phase, script):
        meta = f"role={role}&phase={phase}"
        return f"""<!doctype html><meta charset="utf-8"><title>Browserin fixture</title>
<script>
const role = {json.dumps(role)};
const query = {json.dumps(meta)};
const report = stage => fetch(
    "/report?" + query + "&stage=" + stage + "&stored=" +
    encodeURIComponent(localStorage.getItem("isolation") || ""),
    {{cache: "no-store"}}
);
{script}
</script>"""

    @classmethod
    def probe(cls, role, phase):
        return cls.script(role, phase, """
window.addEventListener("message", event => {
    if (event.origin === location.origin && event.source === popup && event.data === role) {
        setTimeout(() => { document.title = "Browserin fixture complete"; }, 3500);
    }
});
let popup;
report("before").then(() => {
    document.cookie = "isolation=" + role + "; Path=/; SameSite=Lax; Max-Age=3600";
    localStorage.setItem("isolation", role);
    popup = window.open("/popup?" + query, "_blank");
});""")

    @classmethod
    def popup(cls, role, phase):
        return cls.script(role, phase, """
report("popup").then(() => {
    if (window.opener) {
        window.opener.postMessage(role, location.origin);
        window.close();
    }
});""")


def verify(phase):
    for role in sorted(ROLES):
        persisted = phase == "reopen" and role.startswith("regular-")
        expected_before = (role, f"isolation={role}") if persisted else ("", "")
        actual_before = REPORTS.get((phase, role, "before"))
        actual_popup = REPORTS.get((phase, role, "popup"))
        actual_companion = REPORTS.get((phase, role, "companion"))
        print(f"{phase} {role} before={actual_before!r} popup={actual_popup!r} companion={actual_companion!r}")
        assert actual_before == expected_before, f"storage mismatch for {phase}/{role}"
        assert actual_popup == (role, f"isolation={role}"), f"popup lost {role} storage"
        assert actual_companion == (role, f"isolation={role}"), f"companion lost {role} storage"


def main():
    exe = sys.argv[1]
    with (
        tempfile.TemporaryDirectory(prefix="browserin-webkit-") as data,
        ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        origin = f"http://127.0.0.1:{server.server_port}"
        stores = [str(uuid.uuid4()), str(uuid.uuid4())]
        try:
            for phase in ("seed", "reopen"):
                subprocess.run([exe, origin, phase, data, *stores], check=True, timeout=65)
                verify(phase)
        except (subprocess.SubprocessError, AssertionError):
            print(f"Observed WebKit reports: {REPORTS!r}", file=sys.stderr)
            raise
        finally:
            server.shutdown()
            if sys.platform == "darwin":
                subprocess.run([exe, origin, "cleanup", data, *stores], check=True, timeout=30)


if __name__ == "__main__":
    main()
