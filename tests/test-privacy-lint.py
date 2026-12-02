"""Exercise privacy lint against a disposable Git index and synthetic records."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


LINT = Path(__file__).with_name("lint-privacy.py").resolve()


class PrivacyLint(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.git("init", "-q")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def lint(self):
        return subprocess.run([sys.executable, str(LINT)], cwd=self.root,
                              capture_output=True, text=True)

    def test_staged_content_and_paths(self):
        address = "contributor@" + "sample-company.org"
        token = "ghp_" + "aB3cD4eF5gH6" + "iJ7kL8mN9oP0" + "qR1sT2uV3wX4"
        receipt = self.root / "receipt.md"
        receipt.write_text(f"{address}\n{token}\n")
        for name in [".env.production", "backup.p12", "bundle.zip"]:
            (self.root / name).touch()
        self.git("add", "-f", ".")
        receipt.write_text("")
        result = self.lint()
        self.assertEqual(result.returncode, 1)
        for rule in ["personal email", "github-pat", ".env.production", "backup.p12", "bundle.zip"]:
            self.assertIn(rule, result.stdout)
        self.assertFalse(any(secret in result.stdout + result.stderr for secret in (address, token)))

    def test_address_in_filename_is_redacted(self):
        name = "receipt-person@" + "sample-company.org"
        (self.root / name).touch()
        self.git("add", ".")
        result = self.lint()
        self.assertEqual(result.returncode, 1)
        self.assertIn("path SHA-256 prefix", result.stdout)
        self.assertFalse(name in result.stdout + result.stderr)

    def test_utf16_receipt_and_private_key_in_text(self):
        address = "contributor@" + "sample-company.org"
        (self.root / "windows.log").write_text(address, encoding="utf-16")
        # Generate a disposable test key so no key material lives in the fixture.
        subprocess.run(["openssl", "genpkey", "-algorithm", "ED25519", "-out", "notes.txt"],
                       cwd=self.root, check=True, capture_output=True)
        self.git("add", ".")
        result = self.lint()
        self.assertEqual(result.returncode, 1)
        self.assertIn("personal email", result.stdout)
        self.assertIn("private-key", result.stdout)
        self.assertFalse(address in result.stdout + result.stderr)

    def test_reserved_example_in_template(self):
        (self.root / ".env.example").write_text("USER=contributor@example.invalid\n")
        self.git("add", "-f", ".env.example")
        self.assertEqual(self.lint().returncode, 0)


if __name__ == "__main__":
    unittest.main()
