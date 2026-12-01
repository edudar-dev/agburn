"""Synthetic metadata/tree contracts compared with the local reference for P00."""

from __future__ import annotations

import datetime as dt
import json
import os
import sqlite3
from pathlib import Path
from types import SimpleNamespace

import pytest
from conftest import AG_ID, CODEX_CHILD, CODEX_ID
from test_reference_baseline import parity_run as parity_run

DB_STARTED = dt.datetime(2026, 11, 28, 8, tzinfo=dt.timezone.utc)
DB_UPDATED = dt.datetime(2026, 11, 28, 9, tzinfo=dt.timezone.utc)
GRANDCHILD_ID = "55555555-5555-4555-8555-555555555555"
MISSING_ID = "66666666-6666-4666-8666-666666666666"


@pytest.mark.parametrize(("index_records", "title"), [
    (None, "(untitled)"),
    ([], "(untitled)"),
    ([{"id": CODEX_ID, "thread_name": ""}], ""),
    ([{"id": CODEX_ID, "thread_name": "Earlier"},
      {"id": CODEX_ID, "thread_name": ""}], ""),
    ([{"id": CODEX_ID, "thread_name": "Earlier"},
      {"id": CODEX_ID, "thread_name": "Latest"}], "Latest"),
])
def test_reference_codex_index_title_fallback(parity_run, index_records, title):
    run, home, _ = parity_run
    index = home / ".codex/session_index.jsonl"
    if index_records is None:
        index.unlink()
    else:
        index.write_text("".join(json.dumps(record) + "\n" for record in index_records))
    rows = json.loads(run("-a", "codex", "-f", "json"))
    assert [(row["id"], row["title"]) for row in rows] == [(CODEX_ID, title)]


@pytest.mark.parametrize("invalid_id", [[], {}])
def test_reference_codex_empty_title_skips_invalid_id(parity_run, invalid_id):
    run, home, _ = parity_run
    index = home / ".codex/session_index.jsonl"
    records = [{"id": invalid_id, "thread_name": ""},
               {"id": CODEX_ID, "thread_name": ""}]
    index.write_text("".join(json.dumps(record) + "\n" for record in records))
    rows = json.loads(run("-a", "codex", "-f", "json"))
    assert [(row["id"], row["title"]) for row in rows] == [(CODEX_ID, "")]


@pytest.mark.parametrize(("source", "expected"), [
    ("annotation", "Annotation title"),
    ("worker", "Swarm worker: worker-7"),
    ("cli", "(antigravity-cli)"),
    ("brain", "Brain heading"),
    ("empty", "(untitled)"),
])
@pytest.mark.parametrize("has_birthtime", [False, True])
def test_reference_antigravity_title_sources_and_filesystem_span(
    parity_run, monkeypatch, source, expected, has_birthtime,
):
    run, home, usage = parity_run
    root = home / ".gemini" / ("antigravity-cli" if source == "cli" else "antigravity")
    annotation = home / f".gemini/antigravity/annotations/{AG_ID}.pbtxt"
    annotation.unlink()
    if source == "annotation":
        annotation.write_text('title: "Annotation title"\n')
    brain = root / "brain" / AG_ID / "task.md"
    brain.parent.mkdir(parents=True)
    brain.write_text("Preamble\n# Brain heading\n# Later heading\n")
    if source == "empty":
        brain.unlink()
    database = root / "conversations" / f"{AG_ID}.db"
    database.parent.mkdir(parents=True, exist_ok=True)
    with sqlite3.connect(database) as connection:
        connection.execute("CREATE TABLE trajectory_metadata_blob (payload BLOB)")
        if source in ("annotation", "worker"):
            connection.execute("INSERT INTO trajectory_metadata_blob VALUES (?)",
                               (b"\x02worker-7\x42Native swarm worker",))
    original_stat = os.stat

    def controlled_stat(path, *args, **kwargs):
        stat = original_stat(path, *args, **kwargs)
        if os.fspath(path) != str(database):
            return stat
        fields = {name: getattr(stat, name) for name in dir(stat)
                  if name.startswith("st_") and name != "st_birthtime"}
        fields["st_mtime"] = DB_UPDATED.timestamp()
        if has_birthtime:
            fields["st_birthtime"] = DB_STARTED.timestamp()
        return SimpleNamespace(**fields)

    monkeypatch.setattr(os, "stat", controlled_stat)
    monkeypatch.setattr(Path, "stat", lambda path, *args, **kwargs: controlled_stat(
        path, *args, **kwargs,
    ))
    usage[:] = [{"agent": "antigravity", "sessionId": AG_ID, "cost": 1}]
    rows = json.loads(run("-a", "antigravity", "-f", "json"))
    started = DB_STARTED if has_birthtime else DB_UPDATED
    assert [(row["id"], row["title"], row["started"], row["updated"],
             row["duration_seconds"]) for row in rows] == [
        (AG_ID, expected, started.isoformat(), DB_UPDATED.isoformat(),
         int((DB_UPDATED - started).total_seconds())),
    ]


@pytest.mark.parametrize("has_root", [False, True])
def test_reference_codex_deep_tree_and_missing_parent(parity_run, has_root):
    run, home, usage = parity_run
    sessions = home / ".codex/sessions/2026/11/29"
    root_id = CODEX_ID if has_root else MISSING_ID
    child = sessions / "b.jsonl"
    child.write_text(json.dumps({"payload": {
        "id": CODEX_CHILD, "parent_session_id": root_id,
        "timestamp": "2026-11-29T16:05:00Z",
    }}) + "\n")
    (sessions / "grandchild.jsonl").write_text(json.dumps({"payload": {
        "id": GRANDCHILD_ID, "parent_thread_id": CODEX_CHILD,
        "timestamp": "2026-11-29T17:00:00Z",
    }}) + "\n")
    usage[:] = [
        {"agent": "codex", "sessionId": CODEX_CHILD, "cost": 2, "inputTokens": 20},
        {"agent": "codex", "sessionId": GRANDCHILD_ID, "cost": 3, "inputTokens": 30},
    ]
    if has_root:
        usage.append({"agent": "codex", "sessionId": CODEX_ID, "cost": 1,
                      "inputTokens": 10})
    else:
        (sessions / "a.jsonl").unlink()
    rows = json.loads(run("-a", "codex", "-f", "json", "--pct"))
    fields = ("id", "title", "main_cost", "child_cost", "total_cost", "kids",
              "input_tokens", "started", "updated", "duration_seconds", "share_pct")
    assert [tuple(row[field] for field in fields) for row in rows] == [
        (root_id, "Fix flaky test" if has_root else "(untitled)",
         1.0 if has_root else 0.0, 5.0, 6.0 if has_root else 5.0, 2,
         60 if has_root else 50,
         "2026-11-29T16:00:00+00:00" if has_root else "2026-11-29T16:05:00+00:00",
         "2026-11-29T17:00:00+00:00", 3600 if has_root else 3300, 100.0),
    ]
