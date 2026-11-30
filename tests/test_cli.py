import csv
import io
import json

import pytest

from agburn import cli, pricing


@pytest.fixture
def run(fake_home, usage, monkeypatch, capsys):
    monkeypatch.setattr(cli.Path, "home", staticmethod(lambda: fake_home))
    monkeypatch.setattr(pricing, "sessions", lambda: usage)

    def _run(*argv):
        code = cli.main(list(argv))
        return code, capsys.readouterr()
    return _run


def test_pretty(run):
    code, out = run()
    assert code == 0
    assert "Refactor billing export" in out.out
    assert "$12.50" in out.out


def test_json_omits_share_without_pct(run):
    data = json.loads(run("-f", "json")[1].out)
    assert data and "share_pct" not in data[0]
    data = json.loads(run("-f", "json", "-a", "claude", "-p")[1].out)
    assert data[0]["share_pct"] == 100.0


def test_csv(run):
    rows = list(csv.DictReader(io.StringIO(run("-f", "csv")[1].out)))
    assert {r["agent"] for r in rows} == {"claude", "codex", "antigravity"}


def test_limit_forms_with_window(run):
    for argv in (["--since", "2026-01-01", "-n", "1"], ["--since", "2026-01-01", "--limit=1"],
                 ["--since", "2026-01-01", "-n1"]):
        assert len(json.loads(run("-f", "json", *argv)[1].out)) == 1


@pytest.mark.parametrize("argv", [
    ["--since", "2026-13-01"], ["--today", "--now"], ["-p"], ["-i", "0"], ["-n", "0"], ["-w", "-f", "json"],
])
def test_bad_args(run, argv):
    with pytest.raises(SystemExit) as e:
        run(*argv)
    assert e.value.code == 2


def test_pricing_error(run, monkeypatch):
    def boom():
        raise pricing.PricingError("nope")
    monkeypatch.setattr(pricing, "sessions", boom)
    code, out = run()
    assert code == 1 and "nope" in out.err


def test_pricing_parse():
    assert pricing.parse('log line\n{"sessions": [{"a": 1}]}') == [{"a": 1}]
    assert pricing.parse("[]") == []
    assert pricing.parse("no json") == []
