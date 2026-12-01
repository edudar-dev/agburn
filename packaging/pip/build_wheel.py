#!/usr/bin/env python3
"""Build a PEP 427 platform wheel containing the native agburn and ccusage binaries."""

from __future__ import annotations

import argparse
import base64
import hashlib
import re
import zipfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
DEFAULT_OUT_DIR = SCRIPT_DIR / "out"

# Maps release target names to (PEP 427 platform tag, executable suffix).
TARGET_SPECS: dict[str, tuple[str, str]] = {
    "macos-arm64": ("macosx_11_0_arm64", ""),
    "macos-x64": ("macosx_10_12_x86_64", ""),
    "linux-x64": ("manylinux_2_17_x86_64", ""),
    "linux-arm64": ("manylinux_2_17_aarch64", ""),
    "windows-x64": ("win_amd64", ".exe"),
}

UNIX_EXECUTABLE_MODE = 0o100755
UNIX_FILE_MODE = 0o100644
ZIP_UNIX_SYSTEM = 3
ZIP_FIXED_TIMESTAMP = (2024, 1, 1, 0, 0, 0)
CARGO_VERSION_PATTERN = re.compile(r'^version\s*=\s*"([^"]+)"', re.MULTILINE)
WHEEL_COMPONENT_ESCAPE = re.compile(r"[^A-Za-z0-9.]+")


def read_cargo_version(cargo_toml: Path) -> str:
    """Read the package version from Cargo.toml."""
    content = cargo_toml.read_text(encoding="utf-8")
    match = CARGO_VERSION_PATTERN.search(content)
    if not match:
        raise ValueError(f"Could not find package version in {cargo_toml}")
    return match.group(1)


def resolve_doc_file(name: str, stage_dir: Path) -> Path:
    """Locate a required documentation or notice file in stage_dir or repo root."""
    for candidate in (stage_dir / name, REPO_ROOT / name):
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(
        f"Missing required file {name} in {stage_dir} or {REPO_ROOT}"
    )


def record_digest(data: bytes) -> str:
    """Return PEP 427 RECORD sha256=<urlsafe-b64-nopad> digest for data."""
    encoded = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=")
    return f"sha256={encoded.decode('ascii')}"


def make_zip_info(archive_path: str, unix_mode: int) -> zipfile.ZipInfo:
    """Create a deterministic ZipInfo entry with explicit Unix permissions."""
    info = zipfile.ZipInfo(archive_path, date_time=ZIP_FIXED_TIMESTAMP)
    info.create_system = ZIP_UNIX_SYSTEM
    info.external_attr = unix_mode << 16
    info.compress_type = zipfile.ZIP_DEFLATED
    return info


def build_metadata(version: str, readme_text: str) -> bytes:
    """Render PEP 566 Core Metadata for the agburn distribution."""
    headers = "\n".join(
        [
            "Metadata-Version: 2.1",
            "Name: agburn",
            f"Version: {version}",
            "Summary: Per-session cost and token usage for AI coding agents",
            "License: MIT",
            "Requires-Python: >=3.9",
            "Description-Content-Type: text/markdown",
        ]
    )
    return f"{headers}\n\n{readme_text}".encode("utf-8")


def build_wheel_metadata(plat_tag: str) -> bytes:
    """Render PEP 427 WHEEL metadata for a native non-purelib wheel."""
    lines = [
        "Wheel-Version: 1.0",
        "Generator: agburn-build-wheel",
        "Root-Is-Purelib: false",
        f"Tag: py3-none-{plat_tag}",
    ]
    return ("\n".join(lines) + "\n").encode("utf-8")


def build_wheel(
    target: str,
    version: str,
    stage_dir: Path,
    out_dir: Path,
) -> Path:
    """Package staged binaries and metadata into a PEP 427 platform wheel.

    Returns the path to the generated .whl archive.
    """
    if target not in TARGET_SPECS:
        raise ValueError(f"Unsupported target: {target}")
    if not version:
        raise ValueError("Package version must not be empty")
    if not stage_dir.is_dir():
        raise FileNotFoundError(f"Stage directory does not exist: {stage_dir}")

    plat_tag, exe_ext = TARGET_SPECS[target]
    safe_version = WHEEL_COMPONENT_ESCAPE.sub("_", version)
    data_scripts = f"agburn-{safe_version}.data/scripts"
    dist_info = f"agburn-{safe_version}.dist-info"

    binaries: list[tuple[str, bytes]] = []
    for name in (f"agburn{exe_ext}", f"ccusage{exe_ext}"):
        src = stage_dir / name
        if not src.is_file():
            raise FileNotFoundError(f"Missing staged binary: {src}")
        binaries.append((f"{data_scripts}/{name}", src.read_bytes()))

    readme_text = resolve_doc_file("README.md", stage_dir).read_text(encoding="utf-8")
    dist_entries: list[tuple[str, bytes]] = [
        (f"{dist_info}/METADATA", build_metadata(version, readme_text)),
        (f"{dist_info}/WHEEL", build_wheel_metadata(plat_tag)),
        (f"{dist_info}/LICENSE", resolve_doc_file("LICENSE", stage_dir).read_bytes()),
        (
            f"{dist_info}/THIRD_PARTY_NOTICES.md",
            resolve_doc_file("THIRD_PARTY_NOTICES.md", stage_dir).read_bytes(),
        ),
    ]

    out_dir.mkdir(parents=True, exist_ok=True)
    wheel_path = out_dir / f"agburn-{safe_version}-py3-none-{plat_tag}.whl"

    record_lines: list[str] = []
    with zipfile.ZipFile(wheel_path, "w") as zf:
        for archive_path, payload in binaries:
            zf.writestr(make_zip_info(archive_path, UNIX_EXECUTABLE_MODE), payload)
            record_lines.append(
                f"{archive_path},{record_digest(payload)},{len(payload)}"
            )

        for archive_path, payload in dist_entries:
            zf.writestr(make_zip_info(archive_path, UNIX_FILE_MODE), payload)
            record_lines.append(
                f"{archive_path},{record_digest(payload)},{len(payload)}"
            )

        record_path = f"{dist_info}/RECORD"
        record_lines.append(f"{record_path},,")
        record_bytes = ("\n".join(record_lines) + "\n").encode("utf-8")
        zf.writestr(make_zip_info(record_path, UNIX_FILE_MODE), record_bytes)

    return wheel_path


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse command-line arguments for the wheel builder."""
    parser = argparse.ArgumentParser(
        description="Build a PEP 427 platform wheel for agburn."
    )
    parser.add_argument(
        "--target",
        required=True,
        choices=sorted(TARGET_SPECS),
        help="Target platform identifier.",
    )
    parser.add_argument(
        "--version",
        default=None,
        help="Package version (defaults to Cargo.toml package.version).",
    )
    parser.add_argument(
        "--stage-dir",
        required=True,
        type=Path,
        help="Directory containing staged agburn[.exe] and ccusage[.exe].",
    )
    parser.add_argument(
        "--out-dir",
        default=DEFAULT_OUT_DIR,
        type=Path,
        help=f"Output directory for the .whl file (default: {DEFAULT_OUT_DIR}).",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """CLI entry point for building a platform wheel."""
    args = parse_args(argv)
    version = args.version or read_cargo_version(REPO_ROOT / "Cargo.toml")
    wheel_path = build_wheel(
        target=args.target,
        version=version,
        stage_dir=args.stage_dir.resolve(),
        out_dir=args.out_dir.resolve(),
    )
    print(wheel_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
