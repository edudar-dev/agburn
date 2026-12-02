#!/usr/bin/env python3
"""Unit tests for the unified packaging/publish.py orchestrator."""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

PACKAGING_DIR = Path(__file__).resolve().parent
if str(PACKAGING_DIR) not in sys.path:
    sys.path.insert(0, str(PACKAGING_DIR))

import publish  # noqa: E402


class ResolveTargetsTests(unittest.TestCase):
    def test_default_returns_all_targets_in_order(self) -> None:
        args = publish.parse_args(["--from-release", "v0.2.0"])
        self.assertEqual(publish.resolve_targets(args), ["npm", "pypi", "homebrew"])

    def test_only_deduplicates_comma_and_repeated_values(self) -> None:
        args = publish.parse_args(
            ["--from-release", "v0.2.0", "--only", "homebrew,npm", "--only", "npm"]
        )
        self.assertEqual(publish.resolve_targets(args), ["homebrew", "npm"])

    def test_skip_flags_filter_default_and_only_targets(self) -> None:
        args = publish.parse_args(
            ["--from-release", "v0.2.0", "--skip-pypi", "--skip-homebrew"]
        )
        self.assertEqual(publish.resolve_targets(args), ["npm"])

    def test_unknown_target_raises_value_error(self) -> None:
        args = publish.parse_args(["--from-release", "v0.2.0", "--only", "cargo"])
        with self.assertRaises(ValueError):
            publish.resolve_targets(args)

    def test_skipping_all_targets_raises_value_error(self) -> None:
        args = publish.parse_args(
            [
                "--from-release",
                "v0.2.0",
                "--skip-npm",
                "--skip-pypi",
                "--skip-homebrew",
            ]
        )
        with self.assertRaises(ValueError):
            publish.resolve_targets(args)


class BuildCommandTests(unittest.TestCase):
    def test_forwards_target_specific_flags(self) -> None:
        args = publish.parse_args(
            [
                "--from-release",
                "v0.2.0",
                "--dry-run",
                "--npm-otp",
                "123456",
                "--npm-tag",
                "next",
                "--pypi-repository",
                "testpypi",
            ]
        )
        with mock.patch.object(publish.shutil, "which", return_value="/usr/bin/node"):
            npm_cmd = publish.build_command("npm", args)
        self.assertEqual(
            npm_cmd,
            [
                "/usr/bin/node",
                str(publish.NPM_SCRIPT),
                "--from-release",
                "v0.2.0",
                "--otp",
                "123456",
                "--tag",
                "next",
                "--dry-run",
            ],
        )

        pypi_cmd = publish.build_command("pypi", args)
        self.assertEqual(
            pypi_cmd,
            [
                sys.executable,
                str(publish.PYPI_SCRIPT),
                "--from-release",
                "v0.2.0",
                "--repository",
                "testpypi",
                "--dry-run",
            ],
        )

        brew_cmd = publish.build_command("homebrew", args)
        self.assertEqual(
            brew_cmd,
            [
                sys.executable,
                str(publish.HOMEBREW_SCRIPT),
                "--from-release",
                "v0.2.0",
                "--dry-run",
            ],
        )

    def test_missing_node_raises_file_not_found(self) -> None:
        args = publish.parse_args(["--from-release", "v0.2.0"])
        with mock.patch.object(publish.shutil, "which", return_value=None):
            with self.assertRaises(FileNotFoundError):
                publish.build_command("npm", args)


class MainExecutionTests(unittest.TestCase):
    def test_runs_selected_targets_in_order_and_stops_on_failure(self) -> None:
        calls: list[list[str]] = []

        def fake_run(cmd: list[str], check: bool) -> None:
            self.assertTrue(check)
            calls.append(cmd)
            if len(calls) == 1:
                raise subprocess.CalledProcessError(1, cmd)

        with (
            mock.patch.object(publish.shutil, "which", return_value="/usr/bin/node"),
            mock.patch.object(publish.subprocess, "run", side_effect=fake_run),
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                publish.main(["--from-release", "v0.2.0", "--only", "npm,homebrew"])

        self.assertEqual(len(calls), 1)
        self.assertIn(str(publish.NPM_SCRIPT), calls[0])


if __name__ == "__main__":
    unittest.main()
