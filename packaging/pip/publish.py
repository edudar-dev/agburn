#!/usr/bin/env python3
"""Build and upload agburn platform wheels to PyPI."""

from __future__ import annotations

import argparse
import hashlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import build_wheel  # noqa: E402

ARCHIVE_TARGETS: tuple[tuple[str, str], ...] = (
    ("macos-arm64", "tar.gz"),
    ("macos-x64", "tar.gz"),
    ("linux-x64", "tar.gz"),
    ("linux-arm64", "tar.gz"),
    ("windows-x64", "zip"),
)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse CLI arguments for building and uploading PyPI wheels."""
    parser = argparse.ArgumentParser(
        description="Build and upload agburn platform wheels to PyPI."
    )
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument(
        "--from-release",
        help="GitHub release tag (e.g. v0.1.0) to download, verify, build, and upload.",
    )
    source.add_argument(
        "--wheels-dir",
        type=Path,
        help="Directory containing prebuilt .whl files to upload.",
    )
    parser.add_argument(
        "--repository",
        default="pypi",
        help="Twine repository name (default: pypi; e.g. testpypi).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Validate wheels with twine check (if installed) without uploading.",
    )
    parser.add_argument(
        "--build-only",
        type=Path,
        default=None,
        help="Build wheels from --from-release into this directory and exit without uploading.",
    )
    return parser.parse_args(argv)


def verify_checksums(downloads_dir: Path) -> None:
    """Verify downloaded release archives against SHA256SUMS.txt."""
    sums_path = downloads_dir / "SHA256SUMS.txt"
    for raw_line in sums_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line:
            continue
        digest, _, filename = line.partition(" ")
        filename = filename.lstrip(" *")
        archive_path = downloads_dir / filename
        if not archive_path.is_file():
            raise FileNotFoundError(f"Missing release archive: {archive_path}")
        actual = hashlib.sha256(archive_path.read_bytes()).hexdigest()
        if actual != digest.lower():
            raise ValueError(
                f"Checksum mismatch for {filename}: expected {digest}, got {actual}"
            )


def extract_archive(archive_path: Path, dest_dir: Path, ext: str) -> None:
    """Extract a .tar.gz or .zip release archive into dest_dir."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    if ext == "tar.gz":
        with tarfile.open(archive_path, "r:gz") as tf:
            tf.extractall(dest_dir, filter="data")
        return
    with zipfile.ZipFile(archive_path, "r") as zf:
        zf.extractall(dest_dir)


def build_from_release(tag: str, work_dir: Path, wheels_dir: Path | None = None) -> list[Path]:
    """Download release assets for tag, verify checksums, and build all wheels."""
    version = tag.lstrip("v")
    downloads_dir = work_dir / "downloads"
    dist_dir = work_dir / "dist"
    target_wheels_dir = wheels_dir if wheels_dir is not None else work_dir / "wheels"
    downloads_dir.mkdir(parents=True, exist_ok=True)

    subprocess.run(
        ["gh", "release", "download", tag, "--dir", str(downloads_dir), "--clobber"],
        check=True,
    )
    verify_checksums(downloads_dir)

    wheels: list[Path] = []
    for target, ext in ARCHIVE_TARGETS:
        archive_path = downloads_dir / f"agburn-{version}-{target}.{ext}"
        stage_dir = dist_dir / target
        extract_archive(archive_path, stage_dir, ext)
        wheels.append(build_wheel.build_wheel(target, version, stage_dir, target_wheels_dir))

    return wheels


def resolve_twine_cmd() -> list[str]:
    """Locate twine CLI or fall back to python -m twine."""
    twine_bin = shutil.which("twine")
    if twine_bin:
        return [twine_bin]
    return [sys.executable, "-m", "twine"]


def main(argv: list[str] | None = None) -> int:
    """CLI entry point for building and uploading PyPI wheels."""
    args = parse_args(argv)
    if args.build_only and not args.from_release:
        raise ValueError("--build-only requires --from-release")
    with tempfile.TemporaryDirectory(prefix="agburn-pypi-publish-") as tmp:
        if args.from_release:
            out_dir = args.build_only.resolve() if args.build_only else None
            wheels = build_from_release(args.from_release, Path(tmp), out_dir)
        else:
            wheels = sorted(args.wheels_dir.resolve().glob("*.whl"))
            if not wheels:
                raise FileNotFoundError(f"No .whl files found in {args.wheels_dir}")

        if args.build_only:
            for wheel in wheels:
                print(wheel)
            return 0

        twine_cmd = resolve_twine_cmd()
        wheel_args = [str(w) for w in wheels]
        if args.dry_run:
            print("Wheels ready:")
            for wheel in wheels:
                print(f"  {wheel.name}")
            subprocess.run([*twine_cmd, "check", *wheel_args], check=False)
            return 0

        subprocess.run(
            [*twine_cmd, "upload", "--repository", args.repository, *wheel_args],
            check=True,
        )
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
