#!/usr/bin/env python3
"""Smoke test for the PEP 427 platform wheel builder and installed binaries."""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import platform
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
BUILD_WHEEL = SCRIPT_DIR / "build_wheel.py"

SMOKE_VERSION = "0.1.0"
EXPECTED_SCRIPT_MODE = 0o755

HOST_TARGETS: dict[tuple[str, str], tuple[str, str, str]] = {
    ("darwin", "arm64"): ("macos-arm64", "macosx_11_0_arm64", ""),
    ("darwin", "x86_64"): ("macos-x64", "macosx_10_12_x86_64", ""),
    ("linux", "x86_64"): ("linux-x64", "manylinux_2_17_x86_64", ""),
    ("linux", "amd64"): ("linux-x64", "manylinux_2_17_x86_64", ""),
    ("linux", "aarch64"): ("linux-arm64", "manylinux_2_17_aarch64", ""),
    ("linux", "arm64"): ("linux-arm64", "manylinux_2_17_aarch64", ""),
    ("win32", "amd64"): ("windows-x64", "win_amd64", ".exe"),
    ("win32", "x86_64"): ("windows-x64", "win_amd64", ".exe"),
}


def detect_host() -> tuple[str, str, str]:
    """Return (target, plat_tag, exe_ext) for the current host."""
    machine = platform.machine().lower()
    key = (sys.platform, machine)
    if key not in HOST_TARGETS:
        raise RuntimeError(f"Unsupported host platform/arch: {key}")
    return HOST_TARGETS[key]


def sha256_record_digest(data: bytes) -> str:
    """Compute PEP 427 RECORD sha256=<urlsafe-b64-nopad> digest."""
    encoded = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=")
    return f"sha256={encoded.decode('ascii')}"


def verify_wheel_archive(
    wheel_path: Path,
    version: str,
    plat_tag: str,
    exe_ext: str,
) -> None:
    """Verify wheel metadata, permissions, and RECORD SHA-256 hashes."""
    expected_name = f"agburn-{version}-py3-none-{plat_tag}.whl"
    assert wheel_path.name == expected_name, (
        f"Unexpected wheel filename: {wheel_path.name} != {expected_name}"
    )
    assert wheel_path.is_file(), f"Missing wheel file: {wheel_path}"

    dist_info = f"agburn-{version}.dist-info"
    scripts_dir = f"agburn-{version}.data/scripts"
    expected_dist_files = {
        f"{dist_info}/METADATA",
        f"{dist_info}/WHEEL",
        f"{dist_info}/LICENSE",
        f"{dist_info}/THIRD_PARTY_NOTICES.md",
        f"{dist_info}/RECORD",
    }
    expected_scripts = {
        f"{scripts_dir}/agburn{exe_ext}",
        f"{scripts_dir}/ccusage{exe_ext}",
    }

    with zipfile.ZipFile(wheel_path, "r") as zf:
        names = set(zf.namelist())
        missing_dist = expected_dist_files - names
        assert not missing_dist, f"Missing dist-info files: {sorted(missing_dist)}"
        missing_scripts = expected_scripts - names
        assert not missing_scripts, f"Missing script files: {sorted(missing_scripts)}"

        wheel_meta = zf.read(f"{dist_info}/WHEEL").decode("utf-8")
        assert "Root-Is-Purelib: false" in wheel_meta, (
            f"WHEEL must declare Root-Is-Purelib: false:\n{wheel_meta}"
        )
        assert f"Tag: py3-none-{plat_tag}" in wheel_meta, (
            f"WHEEL missing Tag: py3-none-{plat_tag}:\n{wheel_meta}"
        )

        for script_member in expected_scripts:
            info = zf.getinfo(script_member)
            unix_mode = (info.external_attr >> 16) & 0o777
            assert unix_mode == EXPECTED_SCRIPT_MODE, (
                f"{script_member} mode {oct(unix_mode)} != {oct(EXPECTED_SCRIPT_MODE)}"
            )

        record_text = zf.read(f"{dist_info}/RECORD").decode("utf-8")
        recorded_paths: set[str] = set()
        for line in record_text.splitlines():
            parts = line.split(",")
            assert len(parts) == 3, f"Malformed RECORD line: {line!r}"
            member, digest, size_str = parts
            recorded_paths.add(member)
            if member == f"{dist_info}/RECORD":
                assert digest == "" and size_str == "", (
                    f"RECORD self-entry must have empty hash and size: {line!r}"
                )
            else:
                data = zf.read(member)
                assert digest == sha256_record_digest(data), (
                    f"Hash mismatch for {member}: {digest}"
                )
                assert size_str == str(len(data)), (
                    f"Size mismatch for {member}: {size_str} != {len(data)}"
                )

        assert recorded_paths == names, (
            f"RECORD entries mismatch archive contents: {recorded_paths ^ names}"
        )


def env_without_python(home_dir: Path) -> dict[str, str]:
    """Build a clean subprocess environment with Python removed from PATH."""
    env = os.environ.copy()
    env.pop("AGBURN_CCUSAGE", None)
    env["HOME"] = str(home_dir)
    env["USERPROFILE"] = str(home_dir)
    if sys.platform == "win32":
        python_dirs = {
            str(Path(sys.executable).resolve().parent).lower(),
            str(Path(sys.base_prefix).resolve()).lower(),
        }
        filtered = [
            entry
            for entry in env.get("PATH", "").split(os.pathsep)
            if entry and str(Path(entry).resolve()).lower() not in python_dirs
        ]
        env["PATH"] = os.pathsep.join(filtered)
    else:
        # Empty PATH guarantees no Python interpreter is reachable while
        # agburn (native) and #!/bin/sh ccusage still run directly.
        env["PATH"] = ""
    return env


def extract_scripts(wheel_path: Path, version: str, dest_dir: Path) -> None:
    """Extract .data/scripts/* directly into dest_dir, matching pip's layout."""
    prefix = f"agburn-{version}.data/scripts/"
    dest_dir.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(wheel_path, "r") as zf:
        for info in zf.infolist():
            if not info.filename.startswith(prefix) or info.is_dir():
                continue
            rel_name = info.filename[len(prefix) :]
            out_path = dest_dir / rel_name
            out_path.write_bytes(zf.read(info.filename))
            if sys.platform != "win32":
                out_path.chmod(stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)


def run_cli_checks(install_bin: Path, exe_ext: str, home_dir: Path) -> None:
    """Execute the extracted agburn binary without Python on PATH."""
    agburn_exe = install_bin / f"agburn{exe_ext}"
    env = env_without_python(home_dir)

    for flag in ("--version", "--help"):
        res = subprocess.run(
            [str(agburn_exe), flag],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        assert res.returncode == 0, (
            f"agburn {flag} failed ({res.returncode}): {res.stderr}"
        )
        assert "agburn" in res.stdout.lower(), (
            f"Unexpected agburn {flag} output: {res.stdout!r}"
        )

    if sys.platform != "win32":
        res = subprocess.run(
            [str(agburn_exe), "-n", "1", "-f", "json"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        assert res.returncode == 0, (
            f"agburn -n 1 -f json failed ({res.returncode}): {res.stderr}"
        )
        parsed = json.loads(res.stdout)
        assert parsed == [], f"Expected empty JSON session list, got: {parsed!r}"


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse smoke test CLI arguments."""
    parser = argparse.ArgumentParser(description="Smoke-test packaging/pip/build_wheel.py.")
    parser.add_argument(
        "--binary",
        type=Path,
        default=None,
        help="Path to the compiled agburn binary (defaults to target/debug/agburn[.exe]).",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """Run the end-to-end pip wheel smoke test."""
    args = parse_args(argv)
    target, plat_tag, exe_ext = detect_host()
    agburn_bin = (
        args.binary.resolve()
        if args.binary
        else REPO_ROOT / "target" / "debug" / f"agburn{exe_ext}"
    )
    if not agburn_bin.is_file():
        raise FileNotFoundError(
            f"Missing agburn binary at {agburn_bin}. "
            'Run "cargo build --offline --locked" first.'
        )

    with tempfile.TemporaryDirectory(prefix="agburn-pip smoke 🧪-") as tmp:
        temp_root = Path(tmp)
        stage_dir = temp_root / "stage dir 🧪"
        out_dir = temp_root / "wheel out 🧪"
        install_bin = temp_root / "install space 🧪" / "bin"
        home_dir = temp_root / "home dir 🧪"
        stage_dir.mkdir(parents=True, exist_ok=True)
        home_dir.mkdir(parents=True, exist_ok=True)

        staged_agburn = stage_dir / f"agburn{exe_ext}"
        shutil.copy2(agburn_bin, staged_agburn)
        staged_agburn.chmod(EXPECTED_SCRIPT_MODE)

        staged_ccusage = stage_dir / f"ccusage{exe_ext}"
        staged_ccusage.write_text("#!/bin/sh\nprintf '{\"sessions\":[]}\\n'\n", encoding="utf-8")
        staged_ccusage.chmod(EXPECTED_SCRIPT_MODE)

        build_res = subprocess.run(
            [
                sys.executable,
                str(BUILD_WHEEL),
                "--target",
                target,
                "--version",
                SMOKE_VERSION,
                "--stage-dir",
                str(stage_dir),
                "--out-dir",
                str(out_dir),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        assert build_res.returncode == 0, (
            f"build_wheel.py failed ({build_res.returncode}):\n"
            f"stdout: {build_res.stdout}\nstderr: {build_res.stderr}"
        )

        wheel_path = out_dir / f"agburn-{SMOKE_VERSION}-py3-none-{plat_tag}.whl"
        verify_wheel_archive(wheel_path, SMOKE_VERSION, plat_tag, exe_ext)
        extract_scripts(wheel_path, SMOKE_VERSION, install_bin)
        run_cli_checks(install_bin, exe_ext, home_dir)

    print("pip packaging smoke test passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
