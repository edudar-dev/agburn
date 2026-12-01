"""Approved tie ordering and retained legacy Claude tree contracts for P00."""

import json

import pytest
from test_reference_baseline import RECENT_MTIME
from test_reference_baseline import parity_run as parity_run


@pytest.mark.parametrize("reverse_input", [False, True])
def test_approved_tied_activity_order_and_limited_shares(parity_run, monkeypatch, reverse_input):
    run, home, usage = parity_run
    monkeypatch.setenv("HOME", str(home))
    usage[:] = [
        {"sessionId": "alpha", "cost": 1, "lastActivity": "2026-11-30T09:00:00Z"},
        {"sessionId": "beta", "cost": 2, "lastActivity": "2026-11-30T09:00:00Z"},
        {"sessionId": "gamma", "cost": 3, "lastActivity": "2026-11-30T09:00:00Z"},
        {"sessionId": "delta", "cost": 4, "lastActivity": "2026-11-30T09:00:00Z"},
    ]
    if reverse_input:
        usage.reverse()
    rows = json.loads(run("-a", "claude", "-f", "json", "--pct", "-n", "2"))
    assert [(row["id"], row["total_cost"], row["share_pct"], row["share_pct_fmt"])
            for row in rows] == [
        ("gamma", 3.0, 42.9, "42.9%"),
        ("delta", 4.0, 57.1, "57.1%"),
    ]


@pytest.mark.parametrize(("root_title_kind", "title", "main_cost", "started", "duration"), [
    ("custom-title", "Legacy title", 1.0, "08:00", 10800),
    ("ai-title", "AI fallback", 1.0, "08:00", 10800),
    (None, "(untitled)", 0.0, "10:00", 3600),
])
def test_reference_legacy_claude_deep_and_missing_root_trees(
    parity_run, monkeypatch, freeze_mtime,
    root_title_kind, title, main_cost, started, duration,
):
    run, home, usage = parity_run
    monkeypatch.setenv("HOME", str(home))
    project = home / ".config" / "claude" / "projects" / "synthetic"
    sessions = [
        ("root/subagents/child.jsonl", [
            {"timestamp": "2026-11-30T10:00:00Z", "type": "custom-title",
             "customTitle": "Ignored child title"},
        ]),
        ("root/subagents/child/subagents/deep.jsonl", [
            {"timestamp": "2026-11-30T11:00:00Z"},
        ]),
    ]
    usage[:] = [
        {"sessionId": "child", "cost": 2, "inputTokens": 20,
         "cacheReadTokens": 30, "outputTokens": 4},
        {"sessionId": "deep", "cost": 3, "inputTokens": 40,
         "cacheReadTokens": 50, "outputTokens": 6},
    ]
    if root_title_kind:
        records = [
            {"type": "ai-title", "title": "AI fallback",
             "snapshot": {"timestamp": "2026-11-30T08:00:00Z"}},
            [], {"timestamp": "2026-11-30T09:00:00Z"},
        ]
        if root_title_kind == "custom-title":
            records.append({"type": "custom-title", "title": "Legacy title"})
        sessions.append(("root.jsonl", records))
        usage.append({"sessionId": "root", "cost": 1, "inputTokens": 10,
                      "cacheReadTokens": 20, "outputTokens": 2})
    for relative_path, records in sessions:
        path = project / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("{malformed json\n" + "".join(json.dumps(record) + "\n"
                                                    for record in records), encoding="utf-8")
        freeze_mtime(path, RECENT_MTIME)

    rows = json.loads(run("-a", "claude", "-f", "json", "--pct"))
    expected = {
        "agent": "claude", "id": "root", "short_id": "root",
        "started": f"2026-11-30T{started}:00+00:00",
        "updated": "2026-11-30T11:00:00+00:00",
        "started_fmt": f"11-30 {started}", "updated_fmt": "11-30 11:00",
        "duration_seconds": duration, "duration_fmt": "3h00m" if root_title_kind else "1h00m",
        "total_cost": 6.0, "main_cost": main_cost, "child_cost": 5.0,
        "kids": 2, "input_tokens": 70, "cache_tokens": 100, "output_tokens": 12,
        "cache_pct": 58.8, "cache_pct_fmt": "59%", "title": title,
        "share_pct": 100.0, "share_pct_fmt": "100.0%",
    }
    if root_title_kind is None:
        expected.update(total_cost=5.0, input_tokens=60, cache_tokens=80, output_tokens=10,
                        cache_pct=57.1, cache_pct_fmt="57%")
    assert rows == [expected]
