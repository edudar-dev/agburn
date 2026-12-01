"""Synthetic CLI contracts for malformed Codex index IDs."""

import json

import pytest
from conftest import CODEX_ID
from test_reference_baseline import parity_run as parity_run

from agburn.providers import codex


@pytest.mark.parametrize("invalid_id", [None, False, 1, "", " "])
def test_codex_index_skips_invalid_hashable_id(fake_home, invalid_id):
    index = fake_home / ".codex/session_index.jsonl"
    with index.open("a") as stream:
        stream.write(json.dumps({"id": invalid_id, "thread_name": "Invalid ID title"}) + "\n")
    assert codex.collect(fake_home, None).titles == {CODEX_ID: "Fix flaky test"}


@pytest.mark.parametrize("invalid_id", [[], {}, None, False, 1, "", " "])
def test_codex_index_invalid_id_preserves_complete_report(parity_run, invalid_id):
    run, home, _ = parity_run
    index = home / ".codex/session_index.jsonl"
    valid_record = {"id": CODEX_ID, "thread_name": "Later valid title"}
    index.write_text(json.dumps(valid_record) + "\n")
    expected = json.loads(run("-f", "json"))
    records = [{"id": invalid_id, "thread_name": "Malformed ID title"}, valid_record]
    index.write_text("".join(json.dumps(record) + "\n" for record in records))
    assert json.loads(run("-f", "json")) == expected


@pytest.mark.parametrize("argv", [(), ("-a", "codex"), ("--since", "2026-11-29")])
def test_codex_index_malformed_records_preserve_empty_title_overwrite(parity_run, argv):
    run, home, _ = parity_run
    index = home / ".codex/session_index.jsonl"
    clear_title = {"id": CODEX_ID, "thread_name": ""}
    index.write_text(json.dumps(clear_title) + "\n")
    expected = json.loads(run("-f", "json", *argv))
    assert next(row for row in expected if row["id"] == CODEX_ID)["title"] == ""
    records = [
        {"id": CODEX_ID, "thread_name": "Earlier title"},
        {"id": [], "thread_name": "Malformed list ID"},
        {"id": {}, "thread_name": "Malformed object ID"},
        [], None, {}, {"thread_name": "Missing ID"}, {"id": CODEX_ID},
        clear_title,
    ]
    index.write_text("{invalid json\n" + "".join(
        json.dumps(record) + "\n" for record in records))
    assert json.loads(run("-f", "json", *argv)) == expected
