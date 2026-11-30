"""Per-session cost and token usage, via the ccusage CLI."""

from __future__ import annotations

import json
import os
import shlex
import subprocess

# Override with AGBURN_CCUSAGE, e.g. "npx ccusage@<version>" or "ccusage".
DEFAULT_COMMAND = "bunx ccusage@latest"


class PricingError(RuntimeError):
    pass


def command() -> list[str]:
    return shlex.split(os.environ.get("AGBURN_CCUSAGE", DEFAULT_COMMAND))


def sessions(timeout: float = 300) -> list[dict]:
    cmd = command() + ["session", "--json"]
    try:
        proc = subprocess.run(cmd, capture_output=True, timeout=timeout, check=False)
    except FileNotFoundError as e:
        raise PricingError(f"cannot run {cmd[0]!r}: install bun, or set AGBURN_CCUSAGE") from e
    except subprocess.TimeoutExpired as e:
        raise PricingError(f"{' '.join(cmd)} timed out after {timeout:.0f}s") from e
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip().splitlines()[-3:]
        raise PricingError(f"{' '.join(cmd)} exited {proc.returncode}: " + " ".join(err))
    return parse(proc.stdout.decode("utf-8", "replace"))


def parse(raw: str) -> list[dict]:
    """Extract the session list from ccusage output (tolerates leading log noise)."""
    starts = [i for i in (raw.find("{"), raw.find("[")) if i != -1]
    if not starts:
        return []
    try:
        data = json.loads(raw[min(starts):])
    except ValueError as e:
        raise PricingError(f"could not parse ccusage JSON: {e}") from e
    if isinstance(data, list):
        return data
    if isinstance(data, dict):
        return data.get("session") or data.get("sessions") or data.get("data") or []
    return []
