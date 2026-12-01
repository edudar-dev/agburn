import datetime as dt
import json

from conftest import AG_ID, CLAUDE_ID, CLAUDE_SUB, CODEX_CHILD, CODEX_ID

from agburn.providers import antigravity, claude, codex


def test_claude(fake_home):
    m = claude.collect(fake_home, None)
    assert m.titles[CLAUDE_ID] == "Refactor billing export"
    assert CLAUDE_SUB not in m.titles
    assert m.parents[CLAUDE_SUB] == CLAUDE_ID
    assert m.starts[CLAUDE_ID].isoformat() == "2026-11-30T09:00:00.500000+00:00"
    assert m.ends[CLAUDE_SUB].hour == 11


def test_claude_prompt_fallback(fake_home):
    p = next(fake_home.rglob(f"{CLAUDE_ID}.jsonl"))
    p.write_text('{"type":"user","message":{"content":"Line one\\nline two"}}\n')
    assert claude.collect(fake_home, None).titles[CLAUDE_ID] == "Line one line two"


def test_codex(fake_home):
    m = codex.collect(fake_home, None)
    assert m.titles[CODEX_ID] == "Fix flaky test"
    assert m.parents[CODEX_CHILD] == CODEX_ID
    assert (m.ends[CODEX_ID] - m.starts[CODEX_ID]).total_seconds() == 2400


def test_antigravity_keeps_unicode(fake_home):
    m = antigravity.collect(fake_home, None)
    assert m.titles[AG_ID] == 'Café "résumé" 🚀'
    assert AG_ID in m.starts


def test_stale_files_skipped(fake_home, freeze_mtime):
    for p in fake_home.rglob("*.jsonl"):
        freeze_mtime(p, 0)
    since = dt.datetime(2026, 1, 1, tzinfo=dt.timezone.utc)
    assert claude.collect(fake_home, since).starts == {}
    assert codex.collect(fake_home, since).starts == {}


def test_codex_malformed_stale_headers_preserve_valid_tree(fake_home, freeze_mtime):
    sessions = fake_home / ".codex" / "sessions"
    for path in sessions.rglob("*.jsonl"):
        freeze_mtime(path, dt.datetime(2026, 11, 30, tzinfo=dt.timezone.utc).timestamp())
    malformed_payloads = ([1], {"id": []}, {"id": ""},
                          {"id": "bad-parent", "parent_thread_id": [1]})
    for index, payload in enumerate(malformed_payloads):
        path = sessions / f"malformed-{index}.jsonl"
        path.write_text(json.dumps({"payload": payload}) + "\n")
        freeze_mtime(path, 0)
    since = dt.datetime(2026, 1, 1, tzinfo=dt.timezone.utc)
    meta = codex.collect(fake_home, since)
    assert meta.parents == {CODEX_CHILD: CODEX_ID}
    assert set(meta.starts) == {CODEX_ID, CODEX_CHILD}


def test_missing_dirs(tmp_path):
    for mod in (claude, codex, antigravity):
        assert mod.collect(tmp_path, None).titles == {}
