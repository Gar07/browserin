"""Exercise the Debian installer command without changing the host."""

import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


class DebianPackageTest(unittest.TestCase):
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
