"""Codex CLI: ~/.codex/session_index.jsonl and ~/.codex/sessions/**/*.jsonl."""

from __future__ import annotations

import datetime as dt
import json
import os
from pathlib import Path

from ..common import Metadata, parse_ts
from ._util import stale

TAIL_BYTES = 4096


def _read_header(path: Path) -> dict:
    """Read the first record needed to retain a stale session's tree identity."""
    try:
        with open(path, "rb") as fh:
            head = json.loads(fh.readline().decode("utf-8", "replace"))
    except (OSError, ValueError):
        return {}
    if not isinstance(head, dict):
        return {}
    payload = head.get("payload")
    if not isinstance(payload, dict):
        return {}  # Malformed headers cannot supply tree identity.
    sid = payload.get("id")
    return head if isinstance(sid, str) and sid.strip() else {}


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
                if not isinstance(d, dict) or "thread_name" not in d:
                    continue
                sid = d.get("id")
                if not isinstance(sid, str) or not sid.strip():
                    continue  # Malformed IDs cannot identify a session title.
                if d["thread_name"] == "":
                    meta.titles[sid] = ""
                else:
                    meta.set_title(sid, d["thread_name"])

    sessions = home / ".codex" / "sessions"
    headers = []
    recent_ids = set()
    if sessions.is_dir():
        for path in sessions.rglob("*.jsonl"):
            head = _read_header(path)
            payload = head.get("payload") or {}
            sid = payload.get("id")
            if not sid:
                continue
            headers.append((path, head))
            parent = payload.get("parent_thread_id") or payload.get("parent_session_id")
            if isinstance(parent, str) and parent.strip():
                meta.parents[sid] = parent
            if not stale(path, since):
                recent_ids.add(sid)
    active_roots = {meta.root_of(sid) for sid in recent_ids}
    for path, head in headers:
        if meta.root_of(head["payload"]["id"]) in active_roots:
            _read_session(path, head, meta)
    return meta


def _read_session(path: Path, head: dict, meta: Metadata) -> None:
    """Combine the retained header with the tail's last timestamp."""
    try:
        with open(path, "rb") as fh:
            fh.seek(0, os.SEEK_END)
            fh.seek(max(0, fh.tell() - TAIL_BYTES))
            tail = fh.read().decode("utf-8", "replace").splitlines()
    except (OSError, ValueError):
        return
    payload = head.get("payload") or {}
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
        timestamp = d.get("timestamp")
        if not timestamp:
            tail_payload = d.get("payload")
            if not isinstance(tail_payload, dict):
                continue  # Malformed payloads cannot supply a fallback timestamp.
            timestamp = tail_payload.get("timestamp")
        ts = parse_ts(timestamp)
        if ts:
            end = ts
            break
    meta.span(sid, start, end)
