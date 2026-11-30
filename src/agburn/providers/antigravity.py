"""Antigravity IDE & CLI: ~/.gemini/antigravity*/.

These formats are undocumented and were reverse-engineered; expect breakage.
Every reader here is best-effort and must never raise.
"""

from __future__ import annotations

import datetime as dt
import re
import sqlite3
from pathlib import Path

from ..common import UUID_RE, Metadata
from ._util import stale

TITLE_RE = re.compile(r'title:\s*"((?:[^"\\]|\\.)*)"')
SWARM_RE = re.compile(rb"[\x02-\x3f]([a-z0-9][a-z0-9_.-]{1,45})\x42.{0,4}Native swarm worker")
TITLE_CHARS = 60


def _unescape(s: str) -> str:
    """Undo protobuf text-format escapes without mangling non-ASCII text."""
    def repl(m: re.Match[str]) -> str:
        c = m.group(1)
        return {"n": "\n", "t": "\t", "r": "\r"}.get(c, c)
    return re.sub(r"\\(.)", repl, s)


def collect(home: Path, since: dt.datetime | None) -> Metadata:
    meta = Metadata()
    roots = sorted((home / ".gemini").glob("antigravity*")) if (home / ".gemini").is_dir() else []
    for root in roots:
        for path in root.glob("annotations/*.pbtxt"):
            try:
                text = path.read_text(encoding="utf-8", errors="replace")[:4096]
            except OSError:
                continue
            m = TITLE_RE.search(text)
            if m and m.group(1).strip():
                meta.set_title(path.stem, _unescape(m.group(1)).strip()[:TITLE_CHARS])

        for db in root.glob("conversations/*.db"):
            if stale(db, since):
                continue
            _read_db(db, meta, is_cli="antigravity-cli" in root.name)

        for path in root.glob("brain/*/*.md"):
            m = re.search(UUID_RE, str(path))
            if not m or m.group(0) in meta.titles:
                continue
            try:
                head = path.read_text(encoding="utf-8", errors="replace")[:2048]
            except OSError:
                continue
            for line in head.splitlines():
                if line.strip().startswith("# "):
                    meta.set_title(m.group(0), line.strip()[2:2 + TITLE_CHARS])
                    break
    return meta


def _read_db(db: Path, meta: Metadata, is_cli: bool) -> None:
    sid = db.stem
    try:
        st = db.stat()
        born = getattr(st, "st_birthtime", st.st_mtime)
        meta.span(
            sid,
            dt.datetime.fromtimestamp(born, tz=dt.timezone.utc),
            dt.datetime.fromtimestamp(st.st_mtime, tz=dt.timezone.utc),
        )
    except OSError:
        return
    if sid in meta.titles:
        return
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=0.5)
        try:
            row = con.execute("SELECT * FROM trajectory_metadata_blob LIMIT 1").fetchone()
        finally:
            con.close()
    except sqlite3.Error:
        row = None
    if row:
        blob = b"".join(
            x if isinstance(x, (bytes, bytearray)) else str(x).encode("utf-8", "ignore")
            for x in row if x is not None
        )
        m = SWARM_RE.search(blob)
        if m:
            meta.set_title(sid, f"Swarm worker: {m.group(1).decode('utf-8', 'ignore')}")
    if sid not in meta.titles and is_cli:
        meta.set_title(sid, "(antigravity-cli)")
