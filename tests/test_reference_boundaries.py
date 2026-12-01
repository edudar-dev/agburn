"""Self-contained rendering and time-boundary contracts for P00.1."""

import csv
import datetime as dt
import io
import json

import pytest
from conftest import CLAUDE_ID
from test_reference_baseline import CSV_FIELDS, LAUNCHED
from test_reference_baseline import parity_run as parity_run

UNICODE_TITLE = 'Café, "résumé" 東京 🚀'
TABLE_SEPARATOR_PADDING = 25


@pytest.mark.parametrize(("seconds", "displayed"), [
    (0, "0s"), (59, "59s"), (60, "1m"), (3599, "59m"),
    (3600, "1h00m"), (86399, "23h59m"), (86400, "1d0h"), (90061, "1d1h"),
])
def test_reference_duration_display_boundaries(parity_run, seconds, displayed):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": "duration", "cost": 1,
                 "firstActivity": (LAUNCHED - dt.timedelta(seconds=seconds)).isoformat(),
                 "lastActivity": LAUNCHED.isoformat()}]
    row = json.loads(run("-a", "claude", "-f", "json"))[0]
    assert (row["duration_seconds"], row["duration_fmt"]) == (seconds, displayed)
    cells = [cell.strip() for cell in run("-a", "claude").splitlines()[2].split("|")]
    assert cells[4] == displayed


@pytest.mark.parametrize(("tokens", "displayed"), [
    (0, "0"), (999, "999"), (1000, "1.0k"),
    (999999, "1000.0k"), (1000000, "1.00M"), (1234567, "1.23M"),
])
def test_reference_pretty_token_display_boundaries(parity_run, tokens, displayed):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": "tokens", "cost": 1, "inputTokens": tokens,
                 "cacheReadTokens": tokens, "outputTokens": tokens}]
    cells = [cell.strip() for cell in run("-a", "claude").splitlines()[2].split("|")]
    assert cells[9:12] == [displayed] * 3


@pytest.mark.parametrize("output_format", ["pretty", "csv", "json", "jsonl"])
@pytest.mark.parametrize("show_pct", [False, True])
def test_reference_empty_output_contract(parity_run, output_format, show_pct):
    run, _, usage = parity_run
    usage.clear()
    argv = ["-a", "claude", "-f", output_format]
    if show_pct:
        argv.append("--pct")
    output = run(*argv)
    if output_format == "json":
        assert output == "[]\n"
    elif output_format == "jsonl":
        assert output == ""
    elif output_format == "csv":
        fields = CSV_FIELDS.replace("child_cost,kids", "child_cost,share_pct,kids") if show_pct else CSV_FIELDS
        assert output == fields + "\n"
    else:
        lines = output.splitlines()
        fields = ["AGENT", "ID", "STARTED", "UPDATED", "DUR", "TOTAL", "MAIN", "CHILD"]
        if show_pct:
            fields.append("SHARE")
        fields.extend(["KIDS", "IN", "CACHE", "OUT", "CACHE%", "CHAT NAME"])
        assert [cell.strip() for cell in lines[0].split("|")] == fields
        assert lines[1] == "-" * (len(lines[0]) + TABLE_SEPARATOR_PADDING)
        assert lines[2:] == ["(no sessions in window yet)"]


@pytest.mark.parametrize(("output_format", "title"), [
    ("pretty", UNICODE_TITLE), ("csv", UNICODE_TITLE),
    ("json", UNICODE_TITLE), ("jsonl", UNICODE_TITLE),
    ("csv", UNICODE_TITLE + "\nsecond line\tend"),
    ("json", UNICODE_TITLE + "\nsecond line\tend"),
    ("jsonl", UNICODE_TITLE + "\nsecond line\tend"),
])
def test_reference_unicode_titles_and_structured_escaping(parity_run, output_format, title):
    run, home, usage = parity_run
    usage[:] = [{"sessionId": CLAUDE_ID, "cost": 1}]
    path = next(home.glob(f".claude/projects/*/{CLAUDE_ID}.jsonl"))
    path.write_text(json.dumps({"type": "custom-title", "customTitle": title}) + "\n", encoding="utf-8")
    output = run("-a", "claude", "-f", output_format)
    if output_format == "pretty":
        assert len(output.splitlines()) == 3
        assert output.splitlines()[2].split("|")[-1].strip() == title
    else:
        if output_format == "csv":
            rows = list(csv.DictReader(io.StringIO(output)))
        elif output_format == "jsonl":
            rows = [json.loads(line) for line in output.splitlines()]
        else:
            rows = json.loads(output)
        assert [(row["id"], row["title"]) for row in rows] == [(CLAUDE_ID, title)]


@pytest.mark.parametrize("window", [("--since", "2026-11-30"), ("--today",), ("--now",)])
def test_reference_time_window_includes_exact_cutoff(parity_run, window):
    run, _, usage = parity_run
    cutoff = LAUNCHED if window == ("--now",) else LAUNCHED.replace(hour=0)
    usage[:] = [{"sessionId": name, "cost": 1,
                 "lastActivity": (cutoff + dt.timedelta(microseconds=shift)).isoformat()}
                for name, shift in [("before", -1), ("exact", 0), ("after", 1)]]
    usage.append({"sessionId": "unknown-time", "cost": 1})
    rows = json.loads(run("-a", "claude", "-f", "json", *window))
    assert [row["id"] for row in rows] == ["after", "exact"]


def test_intentional_chronological_order_across_timestamp_offsets(parity_run):
    run, _, usage = parity_run
    usage[:] = [
        {"sessionId": "earlier", "cost": 1, "lastActivity": "2026-11-30T16:00:00Z"},
        {"sessionId": "later", "cost": 1, "lastActivity": "2026-11-30T09:00:00-08:00"},
    ]
    rows = json.loads(run("-a", "claude", "-f", "json"))
    assert [(row["id"], row["updated"]) for row in rows] == [
        ("later", "2026-11-30T17:00:00+00:00"),
        ("earlier", "2026-11-30T16:00:00+00:00"),
    ]
