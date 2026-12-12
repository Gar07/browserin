"""Measure two Browserin builds against a loopback page with fresh app directories."""

import argparse
import ctypes as ct
from ctypes import wintypes as wt
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import threading
import time

import psutil

user32 = ct.windll.user32
callback_type = ct.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
user32.EnumWindows.argtypes = (callback_type, wt.LPARAM)
user32.EnumChildWindows.argtypes = (wt.HWND, callback_type, wt.LPARAM)
user32.GetClassNameW.argtypes = (wt.HWND, wt.LPWSTR, ct.c_int)
user32.GetWindowThreadProcessId.argtypes = (wt.HWND, ct.POINTER(wt.DWORD))
user32.GetClientRect.argtypes = (wt.HWND, ct.POINTER(wt.RECT))
user32.GetDpiForWindow.argtypes = (wt.HWND,)
user32.IsWindowEnabled.argtypes = (wt.HWND,)
user32.SetWindowPos.argtypes = (wt.HWND, wt.HWND, ct.c_int, ct.c_int, ct.c_int, ct.c_int, wt.UINT)
user32.PostMessageW.argtypes = (wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
user32.SendMessageTimeoutW.argtypes = (wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM, wt.UINT, wt.UINT, ct.POINTER(ct.c_size_t))

class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        line = b"<title>Browserin benchmark</title><main>Loopback test page</main>"
        self.send_response(200)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(line)))
        self.end_headers()
        self.wfile.write(line)

    def log_message(self, *args):
        pass

def class_name(hwnd):
    output = ct.create_unicode_buffer(128)
    user32.GetClassNameW(hwnd, output, len(output))
    return output.value

def find_window(pid=None):
    found = []
    @callback_type
    def visit(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if (pid is None or owner.value == pid) and class_name(hwnd) == "BrowserinMainWindow":
            found.append(hwnd)
        return True
    user32.EnumWindows(visit, 0)
    return found[0] if found else None

def address_has(hwnd, value):
    result = []
    @callback_type
    def visit(child, _):
        if class_name(child).lower() == "edit" and user32.IsWindowEnabled(child):
            buf = ct.create_unicode_buffer(1024)
            reply = ct.c_size_t()
            user32.SendMessageTimeoutW(child, 0x000D, len(buf), ct.addressof(buf), 2, 100, ct.byref(reply))
            if buf.value == value:
                result.append(child)
        return True
    user32.EnumChildWindows(hwnd, visit, 0)
    return bool(result)

def wait_for(test, description, app):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"{description}: process exited {app.returncode}")
        value = test()
        if value:
            return value
        time.sleep(0.005)
    raise RuntimeError(f"Timed out: {description}")

def sample_process_tree(pid):
    process = psutil.Process(pid)
    memory = process.memory_full_info().uss
    runtimes = set()
    for child in process.children(recursive=True):
        try:
            executable = Path(child.exe())
            memory += child.memory_full_info().uss
        except psutil.NoSuchProcess:
            continue
        if executable.name.lower() == "msedgewebview2.exe":
            runtimes.add(executable.parent.name)
    if len(runtimes) != 1:
        raise RuntimeError(f"Expected one active WebView2 runtime, observed {runtimes}")
    return memory / 2**20, runtimes.pop()

def sample(binary, base, app_id, open_urls):
    with tempfile.TemporaryDirectory(prefix="browserin-bench-", ignore_cleanup_errors=True) as temp:
        root = Path(temp)
        roam = root / "roaming" / app_id
        local = root / "local" / app_id
        roam.mkdir(parents=True)
        local.mkdir(parents=True)
        profile_id = "960b83db-fd02-4451-b217-792c5aff7f6c"
        (local / "profiles" / profile_id).mkdir(parents=True)
        urls = [base + "/first", base + "/second"]
        contents = {
            "profiles.json": [{"id": profile_id, "name": "Benchmark", "color": "#3168CA", "isDefault": True}],
            "preferences.json": {"theme": "system", "restoreSession": not open_urls},
        }
        if not open_urls:
            contents["session.json"] = {"version": 1, "windows": [{
                "active": 0,
                "tabs": [{"profile_id": profile_id, "url": url} for url in urls],
            }]}
        for name, data in contents.items():
            (roam / name).write_text(json.dumps(data), encoding="utf-8")

        env = {**os.environ, "APPDATA": str(roam.parent), "LOCALAPPDATA": str(local.parent)}
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = 0
        start = time.perf_counter()
        launch = [str(binary), urls[0]] if open_urls else [str(binary)]
        with subprocess.Popen(launch, env=env, startupinfo=startup) as app:
            hwnd = None
            try:
                hwnd = wait_for(lambda: find_window(app.pid), "browser window", app)
                if not user32.SetWindowPos(hwnd, None, -16000, -16000, 1100, 760, 0x0054):
                    raise RuntimeError("Browserin test window could not be positioned")
                wait_for(lambda: address_has(hwnd, urls[0]), "first omnibox URL", app)
                startup_ms = (time.perf_counter() - start) * 1000
                time.sleep(0.6)
                if open_urls:
                    subprocess.run(
                        [str(binary), urls[1]], env=env, startupinfo=startup, check=True, timeout=10,
                    )
                    wait_for(lambda: address_has(hwnd, urls[1]), "second omnibox URL", app)
                    time.sleep(0.6)
                rect = wt.RECT()
                user32.GetClientRect(hwnd, ct.byref(rect))
                scale = user32.GetDpiForWindow(hwnd) / 96
                tab_width = max(112, min(214, (rect.right / scale - 250) / 2))
                def select(index):
                    px = int((42 + tab_width * index + 45) * scale)
                    py = int(18 * scale)
                    point = px | (py << 16)
                    with_switch = time.perf_counter()
                    reply = ct.c_size_t()
                    if not user32.SendMessageTimeoutW(hwnd, 0x0201, 1, point, 2, 3000, ct.byref(reply)):
                        raise RuntimeError("Tab click did not complete")
                    user32.PostMessageW(hwnd, 0x0202, 0, point)
                    wait_for(lambda: address_has(hwnd, urls[index]), "omnibox after tab selection", app)
                    return (time.perf_counter() - with_switch) * 1000

                first_tab = 0 if open_urls else 1
                first_switch = select(first_tab)
                time.sleep(0.75)
                warmed = []
                for index in (1 - first_tab, first_tab) * 3:
                    warmed.append(select(index))
                    time.sleep(0.08)
                private_mib, runtime = sample_process_tree(app.pid)
                return runtime, {
                    "startup_ms": startup_ms,
                    "first_switch_ms": first_switch,
                    "warm_switch_ms": statistics.median(warmed),
                    "private_mib": private_mib,
                    "executable_bytes": binary.stat().st_size,
                }
            finally:
                if hwnd:
                    user32.PostMessageW(hwnd, 0x10, 0, 0)
                try:
                    app.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--pairs", type=int, default=5)
    parser.add_argument("--preview", action="store_true", help="Use the Gar07 preview identity for both builds")
    parser.add_argument(
        "--open-urls", action="store_true",
        help="Open both tabs through the executable, including in releases before session restore",
    )
    args = parser.parse_args()
    if args.pairs < 5:
        parser.error("at least five pairs are required")
    if find_window():
        parser.error("close other Browserin windows before benchmarking")
    builds = {label: getattr(args, label).resolve(strict=True) for label in ("baseline", "candidate")}
    app_id = "com.gar07.browserin.preview" if args.preview else "com.browserin.browser"
    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}"
        samples = {label: [] for label in builds}
        order = list(builds)
        runtime = None
        for trial in range(args.pairs):
            for label in order if trial % 2 == 0 else reversed(order):
                observed, row = sample(builds[label], base, app_id, args.open_urls)
                if runtime is not None and observed != runtime:
                    raise RuntimeError(f"WebView2 changed during measurement: {runtime} to {observed}")
                runtime = observed
                samples[label].append(row)
                print(label, {key: round(value, 2) for key, value in row.items()}, flush=True)
        medians = {
            label: {key: round(statistics.median(row[key] for row in rows), 2) for key in rows[0]}
            for label, rows in samples.items()
        }
        print(json.dumps({
            "windows_build": sys.getwindowsversion().build, "webview2": runtime,
            "pairs": args.pairs,
            "tab_setup": "external URLs" if args.open_urls else "restored session",
            "median": medians,
        }))
        server.shutdown()

if __name__ == "__main__":
    main()
