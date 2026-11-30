"""Codex CLI: ~/.codex/session_index.jsonl and ~/.codex/sessions/**/*.jsonl."""

from __future__ import annotations

import datetime as dt
import json
import os
from pathlib import Path

from ..common import Metadata, parse_ts
from ._util import stale

TAIL_BYTES = 4096


def collect(home: Path, since: dt.datetime | None) -> Metadata:
    meta = Metadata()
    index = home / ".codex" / "session_index.jsonl"
    if index.is_file():
        with open(index, encoding="utf-8", errors="replace") as fh:
            for line in fh:
                try:
                    d = json.loads(line)
                except ValueError:
                    continue
                if isinstance(d, dict) and "id" in d and "thread_name" in d:
                    meta.set_title(d["id"], d["thread_name"])

    sessions = home / ".codex" / "sessions"
    if sessions.is_dir():
        for path in sessions.rglob("*.jsonl"):
            if not stale(path, since):
                _read_session(path, meta)
    return meta


def _read_session(path: Path, meta: Metadata) -> None:
    """Only the first line (session_meta) and the tail (last timestamp) are needed."""
    try:
        with open(path, "rb") as fh:
            first = fh.readline().decode("utf-8", "replace")
            fh.seek(0, os.SEEK_END)
            fh.seek(max(0, fh.tell() - TAIL_BYTES))
            tail = fh.read().decode("utf-8", "replace").splitlines()
        head = json.loads(first)
    except (OSError, ValueError):
        return
    payload = head.get("payload") or {} if isinstance(head, dict) else {}
    sid = payload.get("id")
    if not sid:
        return
    start = parse_ts(payload.get("timestamp") or head.get("timestamp"))
    end = start
    for line in reversed(tail):
        try:
            d = json.loads(line)
        except ValueError:
            continue  # first tail line is usually cut mid-record
        if not isinstance(d, dict):
            continue
        ts = parse_ts(d.get("timestamp") or (d.get("payload") or {}).get("timestamp"))
        if ts:
            end = ts
            break
    meta.span(sid, start, end)
    parent = payload.get("parent_thread_id") or payload.get("parent_session_id")
    if parent:
        meta.parents[sid] = parent
