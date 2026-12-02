#!/usr/bin/env python3
"""Publish an agburn GitHub release to npm, PyPI, and Homebrew."""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

PACKAGING_DIR = Path(__file__).resolve().parent
NPM_SCRIPT = PACKAGING_DIR / "npm" / "publish.mjs"
PYPI_SCRIPT = PACKAGING_DIR / "pip" / "publish.py"
HOMEBREW_SCRIPT = PACKAGING_DIR / "homebrew" / "publish.py"

ALL_TARGETS = ("npm", "pypi", "homebrew")


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse CLI arguments for publishing across all registries."""
    parser = argparse.ArgumentParser(
        description="Publish an agburn GitHub release to npm, PyPI, and Homebrew."
    )
    parser.add_argument(
        "--from-release",
        required=True,
        help="GitHub release tag (e.g. v0.2.0) to publish.",
    )
    parser.add_argument(
        "--only",
        action="append",
        default=[],
        help="Comma-separated subset of targets to run (npm, pypi, homebrew).",
    )
    parser.add_argument("--skip-npm", action="store_true", help="Skip npm publish.")
    parser.add_argument("--skip-pypi", action="store_true", help="Skip PyPI publish.")
    parser.add_argument(
        "--skip-homebrew", action="store_true", help="Skip Homebrew tap update."
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Forward --dry-run to each selected publisher.",
    )
    parser.add_argument("--npm-otp", default=None, help="Forward --otp to npm publish.")
    parser.add_argument(
        "--npm-tag", default=None, help="Forward --tag to npm publish."
    )
    parser.add_argument(
        "--pypi-repository",
        default=None,
        help="Forward --repository to PyPI publish (e.g. testpypi).",
    )
    return parser.parse_args(argv)


def resolve_targets(args: argparse.Namespace) -> list[str]:
    """Resolve the ordered list of publish targets from CLI flags."""
    if args.only:
        requested: list[str] = []
        for item in args.only:
            for part in item.split(","):
                name = part.strip().lower()
                if not name:
                    continue
                if name not in ALL_TARGETS:
                    raise ValueError(
                        f"Unknown target {name!r}; expected one of {', '.join(ALL_TARGETS)}"
                    )
                if name not in requested:
                    requested.append(name)
        targets = requested
    else:
        targets = list(ALL_TARGETS)

    skipped = set()
    if args.skip_npm:
        skipped.add("npm")
    if args.skip_pypi:
        skipped.add("pypi")
    if args.skip_homebrew:
        skipped.add("homebrew")

    resolved = [t for t in targets if t not in skipped]
    if not resolved:
        raise ValueError("No publish targets selected")
    return resolved


def build_command(target: str, args: argparse.Namespace) -> list[str]:
    """Build the subprocess command for a single publish target."""
    if target == "npm":
        node_bin = shutil.which("node")
        if not node_bin:
            raise FileNotFoundError("node is required to publish npm packages")
        cmd = [node_bin, str(NPM_SCRIPT), "--from-release", args.from_release]
        if args.npm_otp:
            cmd.extend(["--otp", args.npm_otp])
        if args.npm_tag:
            cmd.extend(["--tag", args.npm_tag])
        if args.dry_run:
            cmd.append("--dry-run")
        return cmd

    if target == "pypi":
        cmd = [sys.executable, str(PYPI_SCRIPT), "--from-release", args.from_release]
        if args.pypi_repository:
            cmd.extend(["--repository", args.pypi_repository])
        if args.dry_run:
            cmd.append("--dry-run")
        return cmd

    if target == "homebrew":
        cmd = [sys.executable, str(HOMEBREW_SCRIPT), "--from-release", args.from_release]
        if args.dry_run:
            cmd.append("--dry-run")
        return cmd

    raise ValueError(f"Unsupported target: {target}")


def main(argv: list[str] | None = None) -> int:
    """CLI entry point for publishing to all selected locations."""
    args = parse_args(argv)
    targets = resolve_targets(args)

    for target in targets:
        cmd = build_command(target, args)
        print(f"==> Publishing {target} ({args.from_release})", flush=True)
        subprocess.run(cmd, check=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
