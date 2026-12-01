"""Claude Code: ~/.claude/projects/**/*.jsonl (and the legacy ~/.config/claude)."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

from ..common import Metadata, parse_ts
from ._util import stale

ROOTS = (".claude/projects", ".config/claude/projects")
PROMPT_CHARS = 55


def collect(home: Path, since: dt.datetime | None) -> Metadata:
    meta = Metadata()
    paths = []
    recent_ids = set()
    for root in ROOTS:
        base = home / root
        if not base.is_dir():
            continue
        for path in base.rglob("*.jsonl"):
            paths.append(path)
            if "subagents" in path.parts:
                idx = path.parts.index("subagents")
                if idx > 0:
                    meta.parents[path.stem] = path.parts[idx - 1]
            if not stale(path, since):
                recent_ids.add(path.stem)
    active_roots = {meta.root_of(sid) for sid in recent_ids}
    for path in paths:
        if meta.root_of(path.stem) in active_roots:
            _read_session(path, meta)
    return meta


def _read_session(path: Path, meta: Metadata) -> None:
    sid = path.stem
    is_subagent = "subagents" in path.parts

    custom = ai = prompt = ""
    first = last = None
    with open(path, encoding="utf-8", errors="replace") as fh:
        for line in fh:
            try:
                d = json.loads(line)
            except ValueError:
                continue
            if not isinstance(d, dict):
                continue
            snap = d.get("snapshot")
            ts = parse_ts(d.get("timestamp") or (snap.get("timestamp") if isinstance(snap, dict) else None))
            if ts:
                first = ts if first is None or ts < first else first
                last = ts if last is None or ts > last else last
            kind = d.get("type")
            if kind == "custom-title":
                custom = d.get("customTitle") or d.get("title") or custom
            elif kind == "ai-title":
                ai = d.get("aiTitle") or d.get("title") or ai
            elif kind == "user" and not prompt:
                msg = d.get("message")
                content = msg.get("content", "") if isinstance(msg, dict) else ""
                if isinstance(content, str) and not content.startswith("<"):
                    prompt = content[:PROMPT_CHARS].replace("\n", " ")
    meta.span(sid, first, last)
    if not is_subagent:
        meta.titles[sid] = custom or ai or prompt or "(untitled)"
