"""Roll ccusage sessions up into one row per root session (subagents folded in)."""

from __future__ import annotations

import datetime as dt
import os
from collections.abc import Iterable
from dataclasses import dataclass, field

from .common import AGENTS, SESSION_ID_RE, Metadata, parse_ts


@dataclass
class Row:
    agent: str
    id: str
    main_cost: float = 0.0
    child_cost: float = 0.0
    kids: int = 0
    input_tokens: int = 0
    cache_tokens: int = 0
    output_tokens: int = 0
    started: dt.datetime | None = None
    updated: dt.datetime | None = None
    title: str = "(untitled)"
    share_pct: float = field(default=0.0)

    @property
    def total_cost(self) -> float:
        return self.main_cost + self.child_cost

    @property
    def total_tokens(self) -> int:
        return self.input_tokens + self.cache_tokens + self.output_tokens

    @property
    def cache_pct(self) -> float | None:
        denom = self.input_tokens + self.cache_tokens
        return round(self.cache_tokens / denom * 100, 1) if denom else None

    @property
    def duration_seconds(self) -> int | None:
        if self.started and self.updated:
            return max(0, int((self.updated - self.started).total_seconds()))
        return None


def session_id(s: dict) -> str:
    raw = str(s.get("period") or s.get("sessionId") or s.get("id") or "")
    m = SESSION_ID_RE.search(raw)
    return m.group(0) if m else os.path.splitext(os.path.basename(raw))[0]


def _int(v: object) -> int:
    try:
        return int(v or 0)
    except (TypeError, ValueError):
        return 0


def _float(v: object) -> float:
    try:
        return float(v or 0)
    except (TypeError, ValueError):
        return 0.0


def _earliest(*xs: dt.datetime | None) -> dt.datetime | None:
    xs2 = [x for x in xs if x]
    return min(xs2) if xs2 else None


def _latest(*xs: dt.datetime | None) -> dt.datetime | None:
    xs2 = [x for x in xs if x]
    return max(xs2) if xs2 else None


def build_rows(usage: Iterable[dict], meta: Metadata, agent: str = "all") -> list[Row]:
    rows = {}
    seen = set()
    for s in usage:
        if not isinstance(s, dict):
            continue
        ag = str(s.get("agent") or "claude").lower()
        if ag not in AGENTS or (agent != "all" and ag != agent):
            continue
        sid = session_id(s)
        if not sid or (ag, sid) in seen:
            continue
        seen.add((ag, sid))
        rid = meta.root_of(sid)
        row = rows.get(rid)
        if row is None:
            row = rows[rid] = Row(agent=ag, id=rid, title=meta.titles.get(rid, "(untitled)"))
        row.agent = ag

        cost = _float(s.get("totalCost") or s.get("costUSD") or s.get("cost"))
        if rid == sid:
            row.main_cost += cost
        else:
            row.child_cost += cost
            row.kids += 1

        cache_read = _int(s.get("cacheReadTokens") or s.get("cachedInputTokens"))
        raw_in = _int(s.get("inputTokens")) + _int(s.get("cacheCreationTokens"))
        # Codex reports inputTokens *including* cached tokens; Claude reports them separately.
        if ag == "codex" and 0 < cache_read <= raw_in:
            raw_in -= cache_read
        row.input_tokens += raw_in
        row.cache_tokens += cache_read
        row.output_tokens += _int(s.get("outputTokens")) + _int(s.get("reasoningOutputTokens"))

        extra = s.get("metadata") if isinstance(s.get("metadata"), dict) else {}
        start = _earliest(
            parse_ts(s.get("firstActivity") or extra.get("firstActivity")), meta.starts.get(sid)
        )
        end = _latest(
            parse_ts(extra.get("lastActivity") or s.get("lastActivity")), meta.ends.get(sid), start
        )
        row.started = _earliest(row.started, start)
        row.updated = _latest(row.updated, end)

    epoch = dt.datetime.min.replace(tzinfo=dt.timezone.utc)
    return sorted(rows.values(), key=lambda r: (r.updated or epoch, r.id), reverse=True)


def select(rows: list[Row], cutoff: dt.datetime | None, limit: int | None) -> list[Row]:
    """Apply the time window and limit, then compute each row's share of the total."""
    if cutoff:
        rows = [r for r in rows if r.updated and r.updated >= cutoff]
    if limit is not None:
        rows = rows[:limit]
    total_cost = sum(r.total_cost for r in rows)
    total_tok = sum(r.total_tokens for r in rows)
    for r in rows:
        if total_cost > 0:
            r.share_pct = round(r.total_cost / total_cost * 100, 1)
        elif total_tok > 0:
            r.share_pct = round(r.total_tokens / total_tok * 100, 1)
        else:
            r.share_pct = 0.0
    return rows
