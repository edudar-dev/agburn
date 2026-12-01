"""Synthetic contracts for structurally malformed Codex tail records."""

import json

import pytest
from conftest import CODEX_ID
from test_reference_baseline import parity_run as parity_run

from agburn.providers import codex

LAST_ACTIVITY = "2026-11-29T16:40:00+00:00"
LATER_ACTIVITY = "2026-11-29T17:00:00+00:00"
MALFORMED_RECORDS = (
    {"payload": [1]},
    {"payload": "invalid"},
    {"payload": 1},
    {"payload": True},
    {"payload": None},
    {},
    [],
    "invalid",
    None,
    {"timestamp": [1], "payload": {}},
    {"timestamp": 1, "payload": {}},
    {"payload": {"timestamp": [1]}},
)


@pytest.mark.parametrize("record", MALFORMED_RECORDS)
def test_codex_malformed_tail_retains_last_activity(fake_home, record):
    path = fake_home / ".codex/sessions/2026/11/29/a.jsonl"
    with path.open("a") as stream:
        stream.write(json.dumps(record) + "\n")
    meta = codex.collect(fake_home, None)
    assert meta.ends[CODEX_ID].isoformat() == LAST_ACTIVITY


@pytest.mark.parametrize("record", [
    {"timestamp": LATER_ACTIVITY, "payload": [1]},
    {"timestamp": LATER_ACTIVITY, "payload": "invalid"},
    {"timestamp": LATER_ACTIVITY},
    {"payload": {"timestamp": LATER_ACTIVITY}},
])
def test_codex_tail_uses_valid_timestamp(fake_home, record):
    path = fake_home / ".codex/sessions/2026/11/29/a.jsonl"
    with path.open("a") as stream:
        stream.write(json.dumps(record) + "\n")
    assert codex.collect(fake_home, None).ends[CODEX_ID].isoformat() == LATER_ACTIVITY


def test_codex_valid_record_after_malformed_tail_survives(fake_home):
    path = fake_home / ".codex/sessions/2026/11/29/a.jsonl"
    records = (*MALFORMED_RECORDS, {"timestamp": LATER_ACTIVITY})
    with path.open("a") as stream:
        stream.write("".join(json.dumps(record) + "\n" for record in records))
    assert codex.collect(fake_home, None).ends[CODEX_ID].isoformat() == LATER_ACTIVITY


def test_codex_malformed_tail_preserves_complete_report(parity_run):
    run, home, _ = parity_run
    expected = json.loads(run("-f", "json"))
    path = home / ".codex/sessions/2026/11/29/a.jsonl"
    with path.open("a") as stream:
        stream.write(json.dumps({"payload": [1]}) + "\n")
    assert json.loads(run("-f", "json")) == expected
