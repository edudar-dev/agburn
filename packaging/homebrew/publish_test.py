#!/usr/bin/env python3
"""Unit tests for packaging/homebrew/publish.py."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HOMEBREW_DIR = Path(__file__).resolve().parent
if str(HOMEBREW_DIR) not in sys.path:
    sys.path.insert(0, str(HOMEBREW_DIR))

import publish  # noqa: E402

SAMPLE_SUMS = "\n".join(
    [
        f"{'A' * 64}  agburn-0.2.0-macos-arm64.tar.gz",
        f"{'b' * 64} *agburn-0.2.0-macos-x64.tar.gz",
        f"{'c' * 64}  agburn-0.2.0-linux-arm64.tar.gz",
        f"{'d' * 64}  agburn-0.2.0-linux-x64.tar.gz",
        f"{'e' * 64}  agburn-0.2.0-windows-x64.zip",
    ]
)


class ParseChecksumsTests(unittest.TestCase):
    def test_parses_standard_and_binary_mode_lines(self) -> None:
        parsed = publish.parse_checksums(f"\n{SAMPLE_SUMS}\n\n")
        self.assertEqual(parsed["agburn-0.2.0-macos-arm64.tar.gz"], "a" * 64)
        self.assertEqual(parsed["agburn-0.2.0-macos-x64.tar.gz"], "b" * 64)
        self.assertEqual(len(parsed), 5)

    def test_rejects_malformed_line(self) -> None:
        with self.assertRaises(ValueError):
            publish.parse_checksums("not-a-sha256 agburn.tar.gz")


class RenderFormulaTests(unittest.TestCase):
    def test_renders_version_homepage_and_all_four_tarballs(self) -> None:
        checksums = publish.parse_checksums(SAMPLE_SUMS)
        formula = publish.render_formula("0.2.0", "edudar/agburn", checksums)
        self.assertIn('homepage "https://agburn.edudar.dev"', formula)
        self.assertIn('version "0.2.0"', formula)
        self.assertIn(f'sha256 "{"a" * 64}"', formula)
        self.assertIn(f'sha256 "{"b" * 64}"', formula)
        self.assertIn(f'sha256 "{"c" * 64}"', formula)
        self.assertIn(f'sha256 "{"d" * 64}"', formula)

    def test_missing_target_checksum_raises_key_error(self) -> None:
        checksums = publish.parse_checksums(SAMPLE_SUMS)
        del checksums["agburn-0.2.0-linux-x64.tar.gz"]
        with self.assertRaises(KeyError):
            publish.render_formula("0.2.0", "edudar/agburn", checksums)


class CloneTapTests(unittest.TestCase):
    def test_uses_token_url_when_homebrew_tap_token_set(self) -> None:
        with (
            mock.patch.dict(publish.os.environ, {"HOMEBREW_TAP_TOKEN": "tok_123"}),
            mock.patch.object(publish.subprocess, "run") as run_mock,
        ):
            publish.clone_tap("edudar/homebrew-agburn", Path("/tmp/tap"))
        run_mock.assert_called_once_with(
            [
                "git",
                "clone",
                "--depth=1",
                "https://x-access-token:tok_123@github.com/edudar/homebrew-agburn.git",
                "/tmp/tap",
            ],
            check=True,
        )

    def test_falls_back_to_gh_when_token_unset(self) -> None:
        with (
            mock.patch.dict(publish.os.environ, {}, clear=True),
            mock.patch.object(publish.subprocess, "run") as run_mock,
        ):
            publish.clone_tap("edudar/homebrew-agburn", Path("/tmp/tap"))
        run_mock.assert_called_once_with(
            [
                "gh",
                "repo",
                "clone",
                "edudar/homebrew-agburn",
                "/tmp/tap",
                "--",
                "--depth=1",
            ],
            check=True,
        )


class MainDryRunTests(unittest.TestCase):
    def test_dry_run_downloads_checksums_and_skips_clone(self) -> None:
        def fake_run(cmd: list[str], check: bool) -> None:
            self.assertTrue(check)
            out_dir = Path(cmd[cmd.index("--dir") + 1])
            (out_dir / "SHA256SUMS.txt").write_text(SAMPLE_SUMS, encoding="utf-8")

        with (
            mock.patch.object(publish.subprocess, "run", side_effect=fake_run) as run_mock,
            mock.patch.object(publish, "clone_tap") as clone_mock,
            mock.patch("builtins.print") as print_mock,
        ):
            rc = publish.main(["--from-release", "v0.2.0", "--dry-run"])

        self.assertEqual(rc, 0)
        run_mock.assert_called_once()
        clone_mock.assert_not_called()
        printed = print_mock.call_args.args[0]
        self.assertIn('version "0.2.0"', printed)


if __name__ == "__main__":
    unittest.main()
