"""Time windows select active trees while retaining their lifetime accounting."""

import datetime as dt
import json
import time
from pathlib import Path

import pytest
from conftest import CLAUDE_ID, CLAUDE_SUB, CODEX_CHILD, CODEX_ID

from agburn import cli, pricing

OLD = "2026-11-28T08:00:00Z"
RECENT = "2026-11-30T11:00:00Z"
RECENT_MTIME = dt.datetime(2026, 11, 30, 12, tzinfo=dt.timezone.utc).timestamp()
STALE_MTIME = 0


@pytest.fixture(autouse=True)
def utc_timezone(monkeypatch):
    monkeypatch.setenv("TZ", "UTC")
    time.tzset()
    yield
    monkeypatch.undo()
    time.tzset()


@pytest.mark.parametrize(("agent", "root", "child", "title"), [
    ("claude", CLAUDE_ID, CLAUDE_SUB, "Refactor billing export"),
    ("codex", CODEX_ID, CODEX_CHILD, "Fix flaky test"),
])
@pytest.mark.parametrize("active_session", ["root", "child"])
def test_window_preserves_lifetime_tree(fake_home, freeze_mtime, monkeypatch, capsys,
                                       agent, root, child, title, active_session):
    active_id = root if active_session == "root" else child
    paths = {}
    for path in fake_home.rglob("*.jsonl"):
        if agent == "claude" and ".claude" in path.parts:
            paths[path.stem] = path
        elif agent == "codex" and "sessions" in path.parts:
            paths[json.loads(path.read_text().splitlines()[0])["payload"]["id"]] = path
    for sid, path in paths.items():
        records = []
        for line in path.read_text().splitlines():
            try:
                record = json.loads(line)
            except ValueError:
                continue
            if isinstance(record, dict):
                record["timestamp"] = RECENT if sid == active_id else OLD
                if isinstance(record.get("payload"), dict):
                    record["payload"].pop("timestamp", None)
                records.append(record)
        path.write_text("".join(json.dumps(record) + "\n" for record in records))
        freeze_mtime(path, RECENT_MTIME if sid == active_id else STALE_MTIME)
    unrelated = paths[root].parent / "unrelated.jsonl"
    unrelated.write_text(json.dumps({"timestamp": OLD, "payload": {"id": "unrelated"}}) + "\n")
    freeze_mtime(unrelated, STALE_MTIME)
    usage = [{"agent": agent, "sessionId": sid, "cost": cost,
              "inputTokens": tokens, "outputTokens": 1, "lastActivity": OLD}
             for sid, cost, tokens in [(root, 10, 100), (child, 2.5, 20), ("unrelated", 99, 999)]]
    monkeypatch.setattr(cli.Path, "home", staticmethod(lambda: fake_home))
    monkeypatch.setattr(pricing, "sessions", lambda: usage)
    real_open = open

    def selected_open(path, *args, **kwargs):
        selected_dir = ".claude" if agent == "claude" else ".codex"
        assert selected_dir in Path(path).parts
        if Path(path) == unrelated:
            assert agent == "codex"  # Claude needs only the path for stale topology.
            class HeaderOnly:
                def __enter__(self):
                    self.file = real_open(path, *args, **kwargs)
                    return self

                def __exit__(self, *exc):
                    self.file.close()

                def readline(self):
                    return self.file.readline()
            return HeaderOnly()
        return real_open(path, *args, **kwargs)

    monkeypatch.setattr("builtins.open", selected_open)
    assert cli.main(["-a", agent, "--since", "2026-11-29", "-f", "json"]) == 0
    captured = capsys.readouterr()
    assert captured.err == ""
    rows = json.loads(captured.out)
    fields = ("id", "title", "main_cost", "child_cost", "total_cost", "kids",
              "input_tokens", "cache_tokens", "output_tokens", "started", "updated",
              "duration_seconds")
    assert [tuple(row[field] for field in fields) for row in rows] == [
        (root, title, 10.0, 2.5, 12.5, 1, 120, 0, 2,
         "2026-11-28T08:00:00+00:00", "2026-11-30T11:00:00+00:00", 183600)]
