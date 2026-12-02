#!/usr/bin/env python3
"""Update the Homebrew tap formula from a published GitHub release."""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import tempfile
from pathlib import Path

DEFAULT_TAP_REPO = "edudar/homebrew-agburn"
DEFAULT_RELEASE_REPO = "edudar/agburn"
SHA256_LINE_RE = re.compile(r"^([0-9a-fA-F]{64})\s+\*?(.+)$")

FORMULA_TEMPLATE = """class Agburn < Formula
  desc "Per-session cost and token usage for AI coding agents"
  homepage "https://agburn.edudar.dev"
  version "{version}"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/{release_repo}/releases/download/v#{{version}}/agburn-#{{version}}-macos-arm64.tar.gz"
      sha256 "{macos_arm64}"
    end

    on_intel do
      url "https://github.com/{release_repo}/releases/download/v#{{version}}/agburn-#{{version}}-macos-x64.tar.gz"
      sha256 "{macos_x64}"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/{release_repo}/releases/download/v#{{version}}/agburn-#{{version}}-linux-arm64.tar.gz"
      sha256 "{linux_arm64}"
    end

    on_intel do
      url "https://github.com/{release_repo}/releases/download/v#{{version}}/agburn-#{{version}}-linux-x64.tar.gz"
      sha256 "{linux_x64}"
    end
  end

  def install
    libexec.install "agburn", "ccusage"
    bin.install_symlink libexec/"agburn"
    doc.install "LICENSE", "README.md", "THIRD_PARTY_NOTICES.md"
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/agburn --version")
    assert_match "Usage: agburn", shell_output("#{{bin}}/agburn --help")
  end
end
"""


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse CLI arguments for updating the Homebrew tap."""
    parser = argparse.ArgumentParser(
        description="Update Formula/agburn.rb in the Homebrew tap from a GitHub release."
    )
    parser.add_argument(
        "--from-release",
        required=True,
        help="GitHub release tag (e.g. v0.2.0) whose SHA256SUMS.txt defines the formula.",
    )
    parser.add_argument(
        "--tap-repo",
        default=DEFAULT_TAP_REPO,
        help=f"Target GitHub tap repository (default: {DEFAULT_TAP_REPO}).",
    )
    parser.add_argument(
        "--release-repo",
        default=DEFAULT_RELEASE_REPO,
        help=f"Source GitHub release repository (default: {DEFAULT_RELEASE_REPO}).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the rendered Formula/agburn.rb without cloning or pushing.",
    )
    return parser.parse_args(argv)


def parse_checksums(sums_text: str) -> dict[str, str]:
    """Parse SHA256SUMS.txt into a mapping of filename -> lowercase hex digest."""
    checksums: dict[str, str] = {}
    for raw_line in sums_text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        match = SHA256_LINE_RE.match(line)
        if not match:
            raise ValueError(f"Malformed SHA256SUMS.txt line: {line}")
        checksums[match.group(2)] = match.group(1).lower()
    return checksums


def require_checksum(checksums: dict[str, str], filename: str) -> str:
    """Return the SHA-256 digest for filename or raise KeyError if missing."""
    if filename not in checksums:
        raise KeyError(f"Missing {filename} in SHA256SUMS.txt")
    return checksums[filename]


def render_formula(version: str, release_repo: str, checksums: dict[str, str]) -> str:
    """Render Formula/agburn.rb for version using digests from checksums."""
    return FORMULA_TEMPLATE.format(
        version=version,
        release_repo=release_repo,
        macos_arm64=require_checksum(checksums, f"agburn-{version}-macos-arm64.tar.gz"),
        macos_x64=require_checksum(checksums, f"agburn-{version}-macos-x64.tar.gz"),
        linux_arm64=require_checksum(checksums, f"agburn-{version}-linux-arm64.tar.gz"),
        linux_x64=require_checksum(checksums, f"agburn-{version}-linux-x64.tar.gz"),
    )


def clone_tap(tap_repo: str, dest_dir: Path) -> None:
    """Clone the Homebrew tap repository using HOMEBREW_TAP_TOKEN if set, else gh."""
    token = os.environ.get("HOMEBREW_TAP_TOKEN", "").strip()
    if token:
        url = f"https://x-access-token:{token}@github.com/{tap_repo}.git"
        subprocess.run(["git", "clone", "--depth=1", url, str(dest_dir)], check=True)
        return
    subprocess.run(
        ["gh", "repo", "clone", tap_repo, str(dest_dir), "--", "--depth=1"],
        check=True,
    )


def main(argv: list[str] | None = None) -> int:
    """CLI entry point for updating the Homebrew tap formula."""
    args = parse_args(argv)
    version = args.from_release.lstrip("v")
    if not version:
        raise ValueError("Resolved version is empty")

    with tempfile.TemporaryDirectory(prefix="agburn-homebrew-publish-") as tmp:
        tmp_path = Path(tmp)
        subprocess.run(
            [
                "gh",
                "release",
                "download",
                args.from_release,
                "--repo",
                args.release_repo,
                "--pattern",
                "SHA256SUMS.txt",
                "--dir",
                str(tmp_path),
                "--clobber",
            ],
            check=True,
        )
        checksums = parse_checksums(
            (tmp_path / "SHA256SUMS.txt").read_text(encoding="utf-8")
        )
        formula = render_formula(version, args.release_repo, checksums)

        if args.dry_run:
            print(formula, end="")
            return 0

        tap_dir = tmp_path / "tap"
        clone_tap(args.tap_repo, tap_dir)
        formula_path = tap_dir / "Formula" / "agburn.rb"
        formula_path.parent.mkdir(parents=True, exist_ok=True)
        formula_path.write_text(formula, encoding="utf-8")

        status = subprocess.run(
            ["git", "status", "--porcelain"],
            cwd=tap_dir,
            capture_output=True,
            text=True,
            check=True,
        )
        if not status.stdout.strip():
            print(f"{args.tap_repo} already up to date for v{version}")
            return 0

        if not os.environ.get("GIT_AUTHOR_NAME"):
            subprocess.run(
                ["git", "config", "user.name", "agburn-release-bot"],
                cwd=tap_dir,
                check=True,
            )
            subprocess.run(
                ["git", "config", "user.email", "noreply@edudar.dev"],
                cwd=tap_dir,
                check=True,
            )

        subprocess.run(["git", "add", "Formula/agburn.rb"], cwd=tap_dir, check=True)
        subprocess.run(
            ["git", "commit", "-m", f"Update agburn to {version}"],
            cwd=tap_dir,
            check=True,
        )
        subprocess.run(["git", "push", "origin", "HEAD"], cwd=tap_dir, check=True)
        print(f"Updated {args.tap_repo} Formula/agburn.rb to {version}")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
