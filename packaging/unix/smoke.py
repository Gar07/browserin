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
    navigation_timing = False

    def do_GET(self):
        if self.path == "/":
            content = b"""<!doctype html><title>Browserin package smoke</title>
                <script>
                const timing = performance.getEntriesByType('navigation')[0];
                fetch('/report?ipc=' + typeof window.ipc + '&timing=' + Boolean(timing));
                </script>"""
        else:
            content = b"ok"
            if self.path.startswith("/report?"):
                Page.isolated = self.path.startswith("/report?ipc=undefined&")
                Page.navigation_timing = self.path.endswith("&timing=true")
                Page.report.set()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)


def request_windows_close(app):
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    visitor = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = (visitor, wintypes.LPARAM)
    user32.GetWindowThreadProcessId.argtypes = (wintypes.HWND, ctypes.POINTER(wintypes.DWORD))
    user32.GetClassNameW.argtypes = (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
    user32.PostMessageW.argtypes = (wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)

    @visitor
    def close_browser(window, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == app.pid:
            name = ctypes.create_unicode_buffer(64)
            user32.GetClassNameW(window, name, len(name))
            if name.value == "BrowserinMainWindow":
                user32.PostMessageW(window, 0x0010, 0, 0)
        return True

    user32.EnumWindows(close_browser, 0)


def stop(app):
    if app.poll() is not None:
        return
    if os.name == "nt":
        request_windows_close(app)
    else:
        app.terminate()
    try:
        result = app.wait(timeout=8)
        if os.name == "nt" and result != 0:
            raise RuntimeError(f"Browserin exited with status {result}")
    except subprocess.TimeoutExpired:
        app.kill()
        app.wait()
        if os.name == "nt":
            raise RuntimeError("Browserin did not close its test window")


def main():
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    # WebView2 children can hold handles briefly after the app exits on Windows.
    with (
        tempfile.TemporaryDirectory(
            prefix="browserin-package-", ignore_cleanup_errors=os.name == "nt"
        ) as data,
        ThreadingHTTPServer(("127.0.0.1", 0), Page) as server,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        environment = {**os.environ, "XDG_DATA_HOME": data}
        if os.name == "nt":
            environment.update(APPDATA=str(Path(data) / "roaming"), LOCALAPPDATA=str(Path(data) / "local"))
        with subprocess.Popen(
            [binary, f"http://127.0.0.1:{server.server_port}/"],
            env=environment,
        ) as app:
            try:
                if not Page.report.wait(45):
                    raise RuntimeError(f"WebView did not run the fixture, exit status {app.poll()}")
                if not Page.isolated:
                    raise RuntimeError("The site WebView exposed the Browserin IPC object")
                if not Page.navigation_timing:
                    raise RuntimeError("The site WebView did not expose navigation timing")
                print("Installed Browserin exposed navigation timing in the site WebView without a host bridge", flush=True)
            finally:
                stop(app)
                server.shutdown()


if __name__ == "__main__":
    main()
