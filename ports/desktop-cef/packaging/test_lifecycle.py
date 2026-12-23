"""Exercise packaging checks without installing anything on the host."""

import plistlib
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch


class PackageTest(unittest.TestCase):
    def test_installed_notices_must_match_the_source(self):
        module = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))
        root = Path(__file__).resolve().parents[3]
        with tempfile.TemporaryDirectory() as temp, patch("sys.platform", "linux"):
            host = module["PackageHost"](Path(temp))
            host.notices = Path(temp)
            (host.notices / "copyright").write_bytes((root / "LICENSE").read_bytes())
            notice = host.notices / "NOTICE"
            notice.write_bytes((root / "NOTICE").read_bytes())
            host.verify_notices()
            notice.write_text("old notice")
            with self.assertRaisesRegex(RuntimeError, "NOTICE"):
                host.verify_notices()

    def test_mac_helpers_have_unique_bundle_identifiers(self):
        verify = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))["verify_mac_helpers"]
        with tempfile.TemporaryDirectory() as temp:
            app = Path(temp) / "Browserin.app"
            contents = app / "Contents"
            contents.mkdir(parents=True)
            parent = plistlib.dumps({"CFBundleIdentifier": "org.test.browser"})
            (contents / "Info.plist").write_bytes(parent)
            with self.assertRaisesRegex(RuntimeError, "sandbox library"):
                verify(app)
            library = contents / "Frameworks/Chromium Embedded Framework.framework/Libraries/libcef_sandbox.dylib"
            library.parent.mkdir(parents=True)
            library.touch()
            with self.assertRaisesRegex(RuntimeError, "Missing CEF helper"):
                verify(app)
            for index, suffix in enumerate(("", " (Renderer)", " (GPU)")):
                helper = contents / "Frameworks" / f"Browserin Helper{suffix}.app" / "Contents"
                helper.mkdir(parents=True)
                (helper / "Info.plist").write_bytes(plistlib.dumps({"CFBundleIdentifier": f"org.test.helper{index}"}))
            verify(app)
            (helper / "Info.plist").write_bytes(parent)
            with self.assertRaisesRegex(RuntimeError, "duplicate"):
                verify(app)

    def test_successful_exit_without_isolation_evidence_is_rejected(self):
        module = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))
        with patch("subprocess.run") as run:
            run.side_effect = [
                Mock(stdout="SMOKE_LOAD_END"),
                Mock(stdout="SHELL_SMOKE_OK: rendered_tabs=1 top=1024x78 stage=1024x606"),
                Mock(stdout="ISOLATION_PROBE_OK: profiles=2"),
            ]
            with self.assertRaisesRegex(RuntimeError, "Missing isolation"):
                module["run_smoke_flags"](Path("browserin-cef"), isolation=True)

    def test_successful_exit_without_rendered_page_is_rejected(self):
        module = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))
        with patch("subprocess.run") as run:
            run.return_value.stdout = ""
            with self.assertRaisesRegex(RuntimeError, "main frame"):
                module["run_smoke_flags"](Path("browserin-cef"))
            run.side_effect = [Mock(stdout="SMOKE_LOAD_END"), Mock(stdout="SHELL_SMOKE_OK: rendered_tabs=0 top=1024x78")]
            with self.assertRaisesRegex(RuntimeError, "rendered shell"):
                module["run_smoke_flags"](Path("browserin-cef"))

    def test_oversized_windows_binary_is_rejected_before_launch(self):
        module = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))
        with tempfile.TemporaryDirectory() as temp:
            binary = Path(temp) / "browserin-cef.exe"
            with binary.open("wb") as fixture:
                fixture.truncate(10_000_000)
            with patch("os.name", "nt"), patch("subprocess.run") as run:
                with self.assertRaisesRegex(RuntimeError, "10 MB"):
                    module["verify_migration_and_rollback"](binary, "2.0.0")
                run.assert_not_called()

    def test_relative_package_is_installed_as_a_local_file(self):
        module = runpy.run_path(str(Path(__file__).with_name("verify-lifecycle.py")))
        with tempfile.TemporaryDirectory(dir=".") as temp, patch("sys.platform", "linux"):
            package = Path(temp).resolve().relative_to(Path.cwd()) / "Browserin-linux-x64.deb"
            package.touch()
            host = module["PackageHost"](Path(temp))
            host.binary = package
            with patch("subprocess.run") as run:
                host.install(package)
                command = run.call_args.args[0]
                self.assertEqual(command[-1], str(package.resolve()))
                self.assertIn("--reinstall", command)
