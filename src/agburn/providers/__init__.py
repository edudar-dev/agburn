"""Readers for each agent's local session files.

Each provider exposes ``collect(home, since) -> Metadata``. ``since`` lets a
provider skip files whose mtime proves they have no activity in the window.
"""

from __future__ import annotations

import datetime as dt
from pathlib import Path
from typing import Callable, Optional

from ..common import Metadata
from . import antigravity, claude, codex

Collector = Callable[[Path, Optional[dt.datetime]], Metadata]

PROVIDERS: dict[str, Collector] = {
    "claude": claude.collect,
    "codex": codex.collect,
    "antigravity": antigravity.collect,
}

