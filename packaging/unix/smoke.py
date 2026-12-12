"""Open the installed browser and verify its live site WebView on loopback."""

import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit


class Page(BaseHTTPRequestHandler):
    report = threading.Event()
    isolated = False
    navigation_timing = False
    pane_reports = []
    timing_reports = []
    panes = threading.Condition()

    def do_GET(self):
        attachment = self.path == "/browserin-smoke.txt"
        if attachment:
            content = b"Browserin download fixture\n"
        elif self.path in {"/", "/?download=1", "/?dual=1", "/?workspace=1"}:
            content = b"""<!doctype html><title>Browserin package smoke</title>
                <script>
                const timing = performance.getEntriesByType('navigation')[0];
                fetch('/report?ipc=' + typeof window.ipc + '&timing=' + Boolean(timing))
                    .then(() => {
                        if (location.search === '?download=1') location.href = '/browserin-smoke.txt';
                    });
                if (location.search === '?dual=1') {
                    let lastWidth = innerWidth;
                    const getEntriesByType = performance.getEntriesByType.bind(performance);
                    performance.getEntriesByType = type => {
                        if (type === 'resource') fetch('/timing-pane?width=' + lastWidth);
                        return getEntriesByType(type);
                    };
                    const inherited = localStorage.getItem('browserin-pane') === 'primary' &&
                        document.cookie.includes('browserin-pane=primary');
                    localStorage.setItem('browserin-pane', 'primary');
                    document.cookie = 'browserin-pane=primary; Path=/; SameSite=Lax';
                    const report = () => {
                        if (innerWidth > 0) lastWidth = innerWidth;
                        return fetch('/pane?' + new URLSearchParams({
                            inherited, ipc: typeof window.ipc, width: innerWidth, ua: navigator.userAgent
                        }));
                    };
                    report();
                    addEventListener('resize', report);
                }
                </script>"""
        else:
            content = b"ok"
            if self.path.startswith("/report?"):
                Page.isolated = self.path.startswith("/report?ipc=undefined&")
                Page.navigation_timing = self.path.endswith("&timing=true")
                Page.report.set()
            elif self.path.startswith("/pane?"):
                params = parse_qs(urlsplit(self.path).query)
                params["http_ua"] = [self.headers.get("User-Agent")]
                with Page.panes:
                    Page.pane_reports.append(params)
                    Page.panes.notify_all()
            elif self.path.startswith("/timing-pane?"):
                params = parse_qs(urlsplit(self.path).query)
                observed = params.get("width", [""])[0]
                if observed.isdecimal():
                    with Page.panes:
                        Page.timing_reports.append(int(observed))
                        Page.panes.notify_all()
        self.send_response(200)
        self.send_header("Content-Length", str(len(content)))
        if attachment:
            self.send_header("Content-Disposition", 'attachment; filename="browserin-smoke.txt"')
            self.send_header("Content-Type", "application/octet-stream")
        else:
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


def x11(*args):
    return subprocess.check_output(["xdotool", *args], text=True, timeout=10)


def window_bounds(app):
    main_window = x11("search", "--onlyvisible", "--pid", str(app.pid)).splitlines()[0]
    geometry = x11("getwindowgeometry", "--shell", main_window)
    width = int(next(line.split("=")[1] for line in geometry.splitlines() if line.startswith("WIDTH=")))
    return main_window, width


def check_dual_view(app):
    main_window, width = window_bounds(app)
    x11("windowfocus", "--sync", main_window, "mousemove", "--window", main_window, str(width - 25), "64", "click", "1")
    x11("key", "--delay", "180", "Tab", "Tab", "Tab", "space", "Escape")

    def observed_widths():
        return {int(entry["width"][0]) for entry in Page.pane_reports}

    with Page.panes:
        expected = {width - 6 - 390, 390}
        if not Page.panes.wait_for(lambda: expected <= observed_widths(), timeout=35):
            raise RuntimeError(f"Expected Dual-View widths {expected}, observed {Page.pane_reports}")
        if any(entry.get("ipc") != ["undefined"] for entry in Page.pane_reports):
            raise RuntimeError("A Dual-View pane exposed a host bridge")
        if not any(entry.get("inherited") == ["true"] and entry["width"] == ["390"] for entry in Page.pane_reports):
            raise RuntimeError("The mobile pane did not share cookie and local storage with its opener")
    print("Installed Dual-View exposed two viewport sizes and shared the profile without site IPC", flush=True)

    def last_ua(pane, after=0):
        return next((row for row in reversed(Page.pane_reports[after:]) if row["width"] == [str(pane)]), {})

    desktop, mobile = width - 6 - 390, 390
    with Page.panes:
        desktop_default = last_ua(desktop)["http_ua"]
        mobile_default = last_ua(mobile)["http_ua"]
        if any("iPhone" in ua for ua in (*desktop_default, *mobile_default)):
            raise RuntimeError("Dual-View overrode the user agent before the setting was enabled")

    for enabled in (True, False):
        x11("mousemove", "--window", main_window, str(width - 25), "64", "click", "1")
        # Dual-View disables the standalone viewport selector, so it is skipped in tab order.
        x11("key", "--delay", "150", "Tab", "Tab", "Tab", "Tab", "space", "Escape")
        with Page.panes:
            observed = len(Page.pane_reports)
        x11("mousemove", "--window", main_window, "105", "64", "click", "1")

        def user_agents_match():
            mobile_info = last_ua(mobile, observed)
            desktop_info = last_ua(desktop, observed)
            desktop_passed = desktop_info.get("ua") == desktop_info.get("http_ua") == desktop_default
            mobile_ua = mobile_info.get("ua", [])
            return (desktop_passed and mobile_ua and mobile_ua == mobile_info.get("http_ua")
                    and ("iPhone" in mobile_ua[0] if enabled else mobile_ua == mobile_default))

        with Page.panes:
            if not Page.panes.wait_for(user_agents_match, timeout=30):
                raise RuntimeError(f"Incorrect pane user agents after toggle={enabled}: {Page.pane_reports[observed:]}")
    print("Dual-View changed and reset the user agent in the Mobile pane only", flush=True)

    for target in (desktop, mobile):
        x11("mousemove", "--window", main_window, str(width - 25), "64", "click", "1")
        # Focus the pane selector after the inspectors, Dual-View, width and user agent.
        x11("key", "--delay", "150", *("Tab",) * 6)
        if target == mobile:
            x11("key", "--delay", "150", "space", "End", "Return")
        x11("key", "--delay", "150", "Tab", "space")
        wanted = [desktop] if target == desktop else [desktop, mobile]
        with Page.panes:
            if not Page.panes.wait_for(lambda: len(Page.timing_reports) >= len(wanted), timeout=25):
                raise RuntimeError(f"No navigation measurement from width {target}: {Page.timing_reports}")
            if Page.timing_reports != wanted:
                raise RuntimeError(f"Expected timing measurements from {wanted}, observed {Page.timing_reports}")
        x11("mousemove", "--window", main_window, str(width - 25), "64", "click", "1")
    print("Installed Dual-View sampled Desktop and Mobile navigation separately", flush=True)


def check_workspaces(app, path, site):
    def workspaces():
        return json.loads(path.read_text(encoding="utf-8")) if path.exists() else []

    def wait_until(check):
        deadline = time.monotonic() + 15
        while not check():
            if time.monotonic() >= deadline or app.poll() is not None:
                raise RuntimeError(f"Expected workspace change, observed {workspaces()}")
            time.sleep(0.1)

    main_window, width = window_bounds(app)
    library_button = ("mousemove", "--window", main_window, str(width - 25), "64", "click", "1")
    x11("windowfocus", "--sync", main_window, *library_button)
    # The Toolbox and default profile controls precede the workspace form.
    x11("key", "--delay", "130", *("Tab",) * 11)
    x11("type", "Fixture Workspace")
    x11("key", "Return")
    wait_until(workspaces)
    saved = workspaces()[0]
    if saved["name"] != "Fixture Workspace" or len(saved["tabs"]) != 1:
        raise RuntimeError(f"Unexpected workspace content {saved}")
    tab = saved["tabs"][0]
    if tab["url"] != site or tab["isEphemeral"] or not tab["profileId"]:
        raise RuntimeError(f"Workspace did not preserve the regular tab {tab}")

    Page.report.clear()
    x11("key", "--delay", "150", "Tab", "Tab", "space")
    if not Page.report.wait(20) or not Page.isolated:
        raise RuntimeError("The saved workspace did not open its site tab")

    x11(*library_button)
    x11("key", "--delay", "130", *("Tab",) * 14)
    x11("key", "--delay", "150", "space", "Escape")
    if workspaces() != [saved]:
        raise RuntimeError("Cancel removed the workspace")
    x11("key", "--delay", "150", "space", "Tab", "space")
    wait_until(lambda: path.exists() and not workspaces())
    print("Installed Browserin saved, opened, and removed a profile workspace", flush=True)


def main():
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    dual_view = sys.argv[2:] == ["--dual-view"]
    workspaces = sys.argv[2:] == ["--workspaces"]
    # WebView2 children can hold handles briefly after the app exits on Windows.
    with (
        tempfile.TemporaryDirectory(
            prefix="browserin-package-", ignore_cleanup_errors=os.name == "nt"
        ) as data,
        ThreadingHTTPServer(("127.0.0.1", 0), Page) as server,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        environment = {**os.environ, "XDG_DATA_HOME": data}
        site = f"http://127.0.0.1:{server.server_port}/"
        site += "?dual=1" if dual_view else "?workspace=1" if workspaces else "?download=1"
        if os.name == "nt":
            roaming = Path(data) / "roaming"
            download = Path(data) / "Downloads"
            download.mkdir()
            for app_id in ("com.browserin.browser", "com.gar07.browserin.preview"):
                settings = roaming / app_id
                settings.mkdir(parents=True)
                (settings / "preferences.json").write_text(
                    json.dumps({"theme": "system", "downloadsDir": str(download)}), encoding="utf-8",
                )
            environment.update(APPDATA=str(roaming), LOCALAPPDATA=str(Path(data) / "local"))
        else:
            home = Path(data) / "home"
            config = Path(data) / "config"
            download = home / "Downloads"
            download.mkdir(parents=True)
            config.mkdir()
            (config / "user-dirs.dirs").write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\n', encoding="utf-8")
            environment.update(HOME=str(home), XDG_CONFIG_HOME=str(config))
        with subprocess.Popen(
            [binary, site],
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
                if dual_view:
                    check_dual_view(app)
                elif workspaces:
                    app_id = "com.gar07.browserin.preview" if Path(binary).name.endswith("-preview") else "com.browserin.browser"
                    check_workspaces(app, Path(data) / app_id / "workspaces.json", site)
                else:
                    deadline = time.monotonic() + 30
                    pattern = "*/browserin-smoke.txt" if sys.platform == "darwin" else "browserin-smoke.txt"
                    expected = b"Browserin download fixture\n"
                    while True:
                        files = list(download.glob(pattern))
                        if len(files) == 1 and files[0].read_bytes() == expected:
                            break
                        if time.monotonic() >= deadline or app.poll() is not None:
                            observed = sorted(str(path.relative_to(download)) for path in download.rglob("*"))
                            raise RuntimeError(
                                f"Browserin did not publish the native download; "
                                f"exit status {app.poll()}, download directory entries: {observed}"
                            )
                        time.sleep(0.1)
                    print("Browserin saved the complete HTTP attachment", flush=True)
            finally:
                stop(app)
                server.shutdown()


if __name__ == "__main__":
    main()
