"""Builds a synthetic $HOME with one session per agent. No real user data."""

from __future__ import annotations

import json
import os
import sqlite3
from pathlib import Path

import pytest

CLAUDE_ID = "11111111-1111-4111-8111-111111111111"
CLAUDE_SUB = "agent-abc123"
CODEX_ID = "22222222-2222-4222-8222-222222222222"
CODEX_CHILD = "33333333-3333-4333-8333-333333333333"
AG_ID = "44444444-4444-4444-8444-444444444444"


def _jsonl(path: Path, records) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r) + "\n" for r in records), encoding="utf-8")


@pytest.fixture
def fake_home(tmp_path: Path) -> Path:
    proj = tmp_path / ".claude" / "projects" / "-tmp-demo"
    _jsonl(proj / f"{CLAUDE_ID}.jsonl", [
        {"type": "user", "timestamp": "2026-11-30T09:00:00.5Z", "message": {"content": "Refactor\nit"}},
        {"type": "ai-title", "aiTitle": "AI title", "timestamp": "2026-11-30T09:00:01Z"},
        {"type": "custom-title", "customTitle": "Refactor billing export"},
        {"type": "assistant", "timestamp": "2026-11-30T10:30:00.123456Z"},
        "not a dict",
    ])
    (proj / f"{CLAUDE_ID}.jsonl").open("a").write("{broken json\n")
    _jsonl(proj / CLAUDE_ID / "subagents" / f"{CLAUDE_SUB}.jsonl", [
        {"type": "user", "timestamp": "2026-11-30T09:10:00Z", "message": {"content": "sub"}},
        {"type": "assistant", "timestamp": "2026-11-30T11:00:00Z"},
    ])

    codex = tmp_path / ".codex"
    _jsonl(codex / "session_index.jsonl", [{"id": CODEX_ID, "thread_name": "Fix flaky test"}])
    _jsonl(codex / "sessions" / "2026" / "11" / "29" / "a.jsonl", [
        {"type": "session_meta", "timestamp": "2026-11-29T16:00:00Z", "payload": {"id": CODEX_ID}},
        {"timestamp": "2026-11-29T16:40:00Z", "payload": {}},
    ])
    _jsonl(codex / "sessions" / "2026" / "11" / "29" / "b.jsonl", [
        {"payload": {"id": CODEX_CHILD, "parent_thread_id": CODEX_ID, "timestamp": "2026-11-29T16:05:00Z"}},
    ])

    ag = tmp_path / ".gemini" / "antigravity"
    (ag / "annotations").mkdir(parents=True)
    (ag / "annotations" / f"{AG_ID}.pbtxt").write_text('title: "Café \\"résumé\\" 🚀"\n', encoding="utf-8")
    (ag / "conversations").mkdir()
    con = sqlite3.connect(ag / "conversations" / f"{AG_ID}.db")
    con.execute("CREATE TABLE trajectory_metadata_blob (b BLOB)")
    con.commit()
    con.close()
    return tmp_path


@pytest.fixture
def usage():
    return [
        {"sessionId": CLAUDE_ID, "totalCost": 10.0, "inputTokens": 100, "cacheCreationTokens": 50,
         "cacheReadTokens": 1000, "outputTokens": 20},
        {"sessionId": f"/x/{CLAUDE_SUB}.jsonl", "totalCost": 2.5, "inputTokens": 10, "outputTokens": 5},
        {"agent": "codex", "sessionId": CODEX_ID, "costUSD": 3.0, "inputTokens": 500,
         "cachedInputTokens": 400, "outputTokens": 10, "reasoningOutputTokens": 7},
        {"agent": "codex", "sessionId": CODEX_CHILD, "cost": 1.0, "inputTokens": 10},
        {"agent": "codex", "sessionId": CODEX_CHILD, "cost": 99.0},  # duplicate, ignored
        {"agent": "antigravity", "sessionId": AG_ID, "totalCost": 0.5},
        {"agent": "gemini", "sessionId": "ignored"},
    ]


@pytest.fixture
def freeze_mtime():
    def _set(path: Path, ts: float) -> None:
        os.utime(path, (ts, ts))
    return _set
