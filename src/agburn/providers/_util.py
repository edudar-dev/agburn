from __future__ import annotations

import datetime as dt
import os
from pathlib import Path


def stale(path: Path, since: dt.datetime | None) -> bool:
    """True if the file was last modified before ``since`` (so it can be skipped)."""
    if since is None:
        return False
    try:
        return os.stat(path).st_mtime < since.timestamp()
    except OSError:
        return True
