"""Synthetic contracts checked against the pre-package reference (P00.1)."""

from __future__ import annotations

import csv
import datetime as dt
import io
import json
import time

import pytest
from conftest import AG_ID, CLAUDE_ID, CODEX_ID

from agburn import cli, pricing

LAUNCHED = dt.datetime(2026, 11, 30, 12, tzinfo=dt.timezone.utc)
RECENT_MTIME = LAUNCHED.timestamp()
CSV_FIELDS = (
    "agent,id,started,updated,duration_seconds,total_cost,main_cost,child_cost,"
    "kids,input_tokens,cache_tokens,output_tokens,cache_pct,title"
)


class FixedClock(dt.datetime):
    @classmethod
    def now(cls, tz=None):
        return LAUNCHED if tz else LAUNCHED.replace(tzinfo=None)


@pytest.fixture
def parity_run(fake_home, usage, freeze_mtime, monkeypatch, capsys):
    monkeypatch.setenv("TZ", "UTC")
    time.tzset()
    monkeypatch.setattr(cli.dt, "datetime", FixedClock)
    monkeypatch.setattr(cli.Path, "home", staticmethod(lambda: fake_home))
    monkeypatch.setattr(pricing, "sessions", lambda: usage)
    # Birthtime cannot be set portably; price timestamps isolate this baseline from it.
    for path in fake_home.rglob("*.db"):
        path.unlink()
    for path in fake_home.rglob("*"):
        if path.is_file():
            if path.suffix == ".jsonl":
                path.write_text(path.read_text().replace("00.5Z", "00.500000Z"))
            freeze_mtime(path, RECENT_MTIME)
    annotation = next(fake_home.rglob("*.pbtxt"))
    annotation.write_text('title: "Review export"\n', encoding="utf-8")
    usage[2] = {"agent": "codex", "sessionId": CODEX_ID, "costUSD": 3.0,
                "inputTokens": 100, "outputTokens": 10}
    usage[5].update(firstActivity="2026-11-28T08:00:00Z",
                    lastActivity="2026-11-28T08:05:00Z")

    def run(*argv):
        code = cli.main(list(argv))
        captured = capsys.readouterr()
        assert code == 0
        assert captured.err == ""
        return captured.out

    yield run, fake_home, usage
    monkeypatch.undo()
    time.tzset()


def test_reference_rollups_ids_tokens_spans_and_order(parity_run):
    run, _, _ = parity_run
    rows = json.loads(run("-f", "json"))
    fields = ("id", "agent", "total_cost", "main_cost", "child_cost", "kids",
              "input_tokens", "cache_tokens", "output_tokens", "cache_pct",
              "started", "updated", "duration_seconds", "title")
    assert [tuple(row[field] for field in fields) for row in rows] == [
        (CLAUDE_ID, "claude", 12.5, 10.0, 2.5, 1, 160, 1000, 25, 86.2,
         "2026-11-30T09:00:00.500000+00:00", "2026-11-30T11:00:00+00:00", 7199,
         "Refactor billing export"),
        (CODEX_ID, "codex", 4.0, 3.0, 1.0, 1, 110, 0, 10, 0.0,
         "2026-11-29T16:00:00+00:00", "2026-11-29T16:40:00+00:00", 2400,
         "Fix flaky test"),
        (AG_ID, "antigravity", 0.5, 0.5, 0.0, 0, 0, 0, 0, None,
         "2026-11-28T08:00:00+00:00", "2026-11-28T08:05:00+00:00", 300,
         "Review export"),
    ]


@pytest.mark.parametrize(("removed", "title"), [
    ((), "Refactor billing export"),
    (("custom-title",), "AI title"),
    (("custom-title", "ai-title"), "Refactor it"),
    (("custom-title", "ai-title", "user"), "(untitled)"),
])
def test_reference_claude_title_precedence(parity_run, removed, title):
    run, home, _ = parity_run
    path = next(home.glob(f".claude/projects/*/{CLAUDE_ID}.jsonl"))
    records = [json.loads(line) for line in path.read_text().splitlines()[:-1]]
    path.write_text("".join(json.dumps(record) + "\n" for record in records
                            if not isinstance(record, dict) or record.get("type") not in removed))
    assert json.loads(run("-a", "claude", "-f", "json"))[0]["title"] == title


@pytest.mark.parametrize(("argv", "ids"), [
    (("-n", "2"), [CLAUDE_ID, CODEX_ID]),
    (("--since", "2026-11-29"), [CLAUDE_ID, CODEX_ID]),
    (("--today",), [CLAUDE_ID]),
    (("--now",), []),
    (("-a", "antigravity"), [AG_ID]),
])
def test_reference_selection(parity_run, argv, ids):
    run, _, _ = parity_run
    assert [row["id"] for row in json.loads(run("-f", "json", *argv))] == ids


@pytest.mark.parametrize(("costs", "tokens", "shares"), [
    ((3, 1), (1, 3), [75.0, 25.0]),
    ((0, 0), (1, 3), [25.0, 75.0]),
    ((0, 0), (0, 0), [0.0, 0.0]),
])
def test_reference_share_denominator(parity_run, costs, tokens, shares):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": str(index), "cost": cost, "inputTokens": token,
                 "lastActivity": f"2026-11-30T0{2-index}:00:00Z"}
                for index, (cost, token) in enumerate(zip(costs, tokens))]
    rows = json.loads(run("-a", "claude", "-p", "-f", "json"))
    assert [row["share_pct"] for row in rows] == shares


def test_reference_limited_share_denominator(parity_run):
    run, _, usage = parity_run
    usage.append({"sessionId": "other", "cost": 100})
    limited = json.loads(run("-a", "claude", "-p", "-n", "1", "-f", "json"))
    assert limited[0]["share_pct"] == 100.0


@pytest.mark.parametrize(("argv", "last_index"), [((), 2), (("--today",), 0)])
def test_reference_default_limit_and_unlimited_window(parity_run, argv, last_index):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": f"session-{index:02}", "cost": 1,
                 "lastActivity": f"2026-11-30T10:{index:02}:00Z"} for index in range(17)]
    assert [row["id"] for row in json.loads(run("-f", "json", *argv))] == [
        f"session-{index:02}" for index in range(16, last_index - 1, -1)]


def test_reference_csv_values_and_quoting(parity_run):
    run, home, _ = parity_run
    next(home.rglob("*.pbtxt")).write_text('title: "Review, export"\n')
    output = run("-f", "csv", "-a", "antigravity", "-p")
    reader = csv.DictReader(io.StringIO(output))
    assert reader.fieldnames == CSV_FIELDS.replace(
        "child_cost,kids", "child_cost,share_pct,kids").split(",")
    assert list(reader) == [dict(zip(reader.fieldnames, [
        "antigravity", AG_ID, "2026-11-28T08:00:00+00:00", "2026-11-28T08:05:00+00:00",
        "300", "0.5", "0.5", "0.0", "100.0", "0", "0", "0", "0", "", "Review, export",
    ]))]


def test_reference_pretty_display_cells(parity_run):
    run, _, _ = parity_run
    lines = run("-a", "claude", "-p").splitlines()
    assert [cell.strip() for cell in lines[2].split("|")] == [
        "claude", "11111111", "11-30 09:00", "11-30 11:00", "1h59m", "$12.50",
        "$10.00", "$2.50", "100.0%", "+1", "160", "1.0k", "25", "86%",
        "Refactor billing export",
    ]


def test_reference_watch_refreshes_without_sleeping(parity_run, monkeypatch):
    run, _, _ = parity_run
    sleeps = []

    def interrupt_after_two(interval):
        sleeps.append(interval)
        if len(sleeps) == 2:
            raise KeyboardInterrupt

    monkeypatch.setattr(cli.time, "sleep", interrupt_after_two)
    output = run("-a", "claude", "-w", "-i", "3")
    assert output.count("last refreshed: 12:00:00 UTC | every 3s — Ctrl+C to stop") == 2
    assert output.count("Refactor billing export") == 2
    assert sleeps == [3, 3]
