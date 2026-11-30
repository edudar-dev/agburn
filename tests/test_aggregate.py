import datetime as dt

from conftest import AG_ID, CLAUDE_ID, CODEX_ID

from agburn.aggregate import build_rows, select
from agburn.common import Metadata
from agburn.providers import PROVIDERS


def _meta(home):
    m = Metadata()
    for collect in PROVIDERS.values():
        m.merge(collect(home, None))
    return m


def test_rollup(fake_home, usage):
    rows = {r.id: r for r in build_rows(usage, _meta(fake_home))}
    assert set(rows) == {CLAUDE_ID, CODEX_ID, AG_ID}

    c = rows[CLAUDE_ID]
    assert (c.main_cost, c.child_cost, c.kids) == (10.0, 2.5, 1)
    assert (c.input_tokens, c.cache_tokens, c.output_tokens) == (160, 1000, 25)
    assert c.updated.hour == 11  # subagent extends the parent's span

    x = rows[CODEX_ID]
    assert (x.main_cost, x.child_cost, x.kids) == (3.0, 1.0, 1)
    assert x.input_tokens == 110  # 500 - 400 cached + 10 from child
    assert x.output_tokens == 17


def test_agent_filter_and_order(fake_home, usage):
    rows = build_rows(usage, _meta(fake_home), "codex")
    assert [r.id for r in rows] == [CODEX_ID]
    all_rows = build_rows(usage, _meta(fake_home))
    assert all_rows[0].id == CLAUDE_ID or all_rows[0].updated >= all_rows[1].updated


def test_select_cutoff_limit_share(fake_home, usage):
    rows = build_rows(usage, _meta(fake_home))
    cut = dt.datetime(2026, 11, 30, tzinfo=dt.timezone.utc)
    picked = select(rows, cut, None)
    assert CODEX_ID not in [r.id for r in picked]
    assert len(select(rows, None, 1)) == 1
    shares = select(build_rows(usage, _meta(fake_home)), None, None)
    assert abs(sum(r.share_pct for r in shares) - 100) < 0.5
