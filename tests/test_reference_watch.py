"""Finite watch recovery and launch-anchor contracts for P00.1."""

import csv
import datetime as dt
import io
import json

import pytest
from conftest import CLAUDE_ID
from test_reference_baseline import CSV_FIELDS, LAUNCHED
from test_reference_baseline import parity_run as parity_run

from agburn import cli, pricing

WATCH_INTERVAL = 3
RECOVERY_REFRESHES = 3
ANCHOR_REFRESHES = 2
REFRESH_ADVANCE = dt.timedelta(hours=1)
PRICING_FAILURE = "synthetic pricing unavailable"


@pytest.mark.parametrize("output_format", ["pretty", "csv", "jsonl"])
@pytest.mark.parametrize("failure_first", [True, False])
def test_watch_recovers_from_pricing_failure(
    parity_run, monkeypatch, capsys, output_format, failure_first,
):
    first = [{"sessionId": CLAUDE_ID, "cost": 1}]
    recovered = [{"sessionId": CLAUDE_ID, "cost": 2}]
    failure = pricing.PricingError(PRICING_FAILURE)
    attempts = iter([failure, first, recovered] if failure_first else [first, failure, recovered])
    sleeps = []

    def next_pricing():
        attempt = next(attempts)
        if isinstance(attempt, pricing.PricingError):
            raise attempt
        return attempt

    def interrupt_after_attempts(interval):
        sleeps.append(interval)
        if len(sleeps) == RECOVERY_REFRESHES:
            raise KeyboardInterrupt

    monkeypatch.setattr(pricing, "sessions", next_pricing)
    monkeypatch.setattr(cli.time, "sleep", interrupt_after_attempts)
    assert cli.main(["-a", "claude", "--watch", "-i", str(WATCH_INTERVAL),
                     "-f", output_format]) == 0
    captured = capsys.readouterr()
    assert captured.err == f"agburn: {PRICING_FAILURE}\n"
    assert sleeps == [WATCH_INTERVAL] * RECOVERY_REFRESHES
    with pytest.raises(StopIteration):
        next(attempts)
    output = captured.out
    assert PRICING_FAILURE not in output
    if output_format == "pretty":
        assert output.count("last refreshed: 12:00:00 UTC | every 3s — Ctrl+C to stop") == RECOVERY_REFRESHES
        assert output.count("Refactor billing export") == 2
        cells = [line.split("|") for line in output.splitlines()
                 if "Refactor billing export" in line]
        assert [row[5].strip() for row in cells] == ["$1.00", "$2.00"]
        assert output.endswith("Stopped.\n")
    else:
        assert "Stopped." not in output
        assert "last refreshed:" not in output
        if output_format == "csv":
            assert output.count(CSV_FIELDS) == 1
            rows = list(csv.DictReader(io.StringIO(output)))
        else:
            rows = [json.loads(line) for line in output.splitlines()]
        assert [row["id"] for row in rows] == [CLAUDE_ID, CLAUDE_ID]
        assert [float(row["total_cost"]) for row in rows] == [1, 2]


@pytest.mark.parametrize("output_format", ["pretty", "csv", "jsonl"])
def test_watch_now_keeps_launch_cutoff_as_clock_advances(
    parity_run, monkeypatch, output_format,
):
    run, _, usage = parity_run
    clock = [LAUNCHED]
    sleeps = []

    class AdvancingClock(dt.datetime):
        @classmethod
        def now(cls, tz=None):
            return clock[0] if tz else clock[0].replace(tzinfo=None)

    usage[:] = [{"sessionId": name, "cost": 1,
                 "lastActivity": (LAUNCHED + dt.timedelta(microseconds=shift)).isoformat()}
                for name, shift in [("before", -1), ("exact", 0), ("after", 1)]]

    def advance_then_interrupt(interval):
        sleeps.append(interval)
        if len(sleeps) == ANCHOR_REFRESHES:
            raise KeyboardInterrupt
        clock[0] += REFRESH_ADVANCE
        usage.append({"sessionId": "later", "cost": 1,
                      "lastActivity": (LAUNCHED + REFRESH_ADVANCE / 2).isoformat()})

    monkeypatch.setattr(cli.dt, "datetime", AdvancingClock)
    monkeypatch.setattr(cli.time, "sleep", advance_then_interrupt)
    output = run("-a", "claude", "--watch", "--now", "-i", str(WATCH_INTERVAL),
                 "-f", output_format)
    assert sleeps == [WATCH_INTERVAL] * ANCHOR_REFRESHES
    expected_ids = ["after", "exact", "later", "after", "exact"]
    if output_format == "pretty":
        assert "last refreshed: 12:00:00 UTC (since 12:00:00)" in output
        assert "last refreshed: 13:00:00 UTC (since 12:00:00)" in output
        rows = [line.split("|") for line in output.splitlines() if "(untitled)" in line]
        assert [row[1].strip() for row in rows] == expected_ids
    else:
        if output_format == "csv":
            assert output.count(CSV_FIELDS) == 1
            rows = list(csv.DictReader(io.StringIO(output)))
        else:
            rows = [json.loads(line) for line in output.splitlines()]
        assert [row["id"] for row in rows] == expected_ids
