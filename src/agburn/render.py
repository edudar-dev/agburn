"""Output formats: pretty table, CSV, JSON."""

from __future__ import annotations

import csv
import datetime as dt
import json
from typing import IO

from .aggregate import Row

COST_DECIMAL_PLACES = 6
PRETTY_COST_DECIMAL_PLACES = 3


def fmt_tokens(n: int) -> str:
    if n >= 1_000_000:
        return f"{n / 1e6:.2f}M"
    if n >= 1_000:
        return f"{n / 1e3:.1f}k"
    return str(n)


def fmt_duration(seconds: int | None) -> str:
    if seconds is None:
        return "-"
    s = seconds
    if s < 60:
        return f"{s}s"
    if s < 3600:
        return f"{s // 60}m"
    if s < 86400:
        return f"{s // 3600}h{(s % 3600) // 60:02d}m"
    return f"{s // 86400}d{(s % 86400) // 3600}h"


def _usd(x: float) -> str:
    amount = f"${round(x, COST_DECIMAL_PLACES):.{PRETTY_COST_DECIMAL_PLACES}f}"
    return amount[:-1] if amount.endswith("0") else amount


def _local(d: dt.datetime | None) -> dt.datetime | None:
    return d.astimezone() if d else None


def to_dict(r: Row, show_pct: bool) -> dict:
    started, updated = _local(r.started), _local(r.updated)
    d = {
        "agent": r.agent,
        "id": r.id,
        "short_id": r.id[:8],
        "started": started.isoformat() if started else "",
        "updated": updated.isoformat() if updated else "",
        "started_fmt": started.strftime("%m-%d %H:%M") if started else "-",
        "updated_fmt": updated.strftime("%m-%d %H:%M") if updated else "-",
        "duration_seconds": r.duration_seconds,
        "duration_fmt": fmt_duration(r.duration_seconds),
        "total_cost": round(r.total_cost, COST_DECIMAL_PLACES),
        "main_cost": round(r.main_cost, COST_DECIMAL_PLACES),
        "child_cost": round(r.child_cost, COST_DECIMAL_PLACES),
        "share_pct": r.share_pct,
        "share_pct_fmt": f"{r.share_pct:.1f}%",
        "kids": r.kids,
        "input_tokens": r.input_tokens,
        "cache_tokens": r.cache_tokens,
        "output_tokens": r.output_tokens,
        "cache_pct": r.cache_pct,
        "cache_pct_fmt": f"{r.cache_pct:.0f}%" if r.cache_pct is not None else "-",
        "title": r.title,
    }
    if not show_pct:
        del d["share_pct"]
        del d["share_pct_fmt"]
    return d


def render_json(rows: list[Row], out: IO[str], show_pct: bool) -> None:
    json.dump([to_dict(r, show_pct) for r in rows], out, indent=2, ensure_ascii=False)
    out.write("\n")


def render_jsonl(rows: list[Row], out: IO[str], show_pct: bool) -> None:
    for r in rows:
        out.write(json.dumps(to_dict(r, show_pct), ensure_ascii=False) + "\n")


def render_csv(rows: list[Row], out: IO[str], show_pct: bool, header: bool = True) -> None:
    dicts = [to_dict(r, show_pct) for r in rows]
    fields = [
        "agent", "id", "started", "updated", "duration_seconds",
        "total_cost", "main_cost", "child_cost",
    ]
    if show_pct:
        fields.append("share_pct")
    fields.extend([
        "kids", "input_tokens", "cache_tokens", "output_tokens", "cache_pct", "title",
    ])
    w = csv.DictWriter(out, fieldnames=fields, extrasaction="ignore", lineterminator="\n")
    if header:
        w.writeheader()
    w.writerows(dicts)


def render_pretty(rows: list[Row], out: IO[str], show_pct: bool) -> None:
    pct_hdr = f" | {'SHARE':>6}" if show_pct else ""
    hdr = (
        f"{'AGENT':<11} | {'ID':<8} | {'STARTED':<11} | {'UPDATED':<11} | {'DUR':>6} | "
        f"{'TOTAL':>7} | {'MAIN':>7} | {'CHILD':>7}{pct_hdr} | {'KIDS':>4} | {'IN':>7} | "
        f"{'CACHE':>8} | {'OUT':>7} | {'CACHE%':>6} | CHAT NAME"
    )
    out.write(hdr + "\n" + "-" * (len(hdr) + 25) + "\n")
    if not rows:
        out.write("(no sessions in window yet)\n")
        return
    for r in rows:
        started, updated = _local(r.started), _local(r.updated)
        kids = f"+{r.kids}" if r.kids else "0"
        pct = f" | {r.share_pct:>5.1f}%" if show_pct else ""
        cache = f"{r.cache_pct:.0f}%" if r.cache_pct is not None else "-"
        out.write(
            f"{r.agent:<11} | {r.id[:8]:<8} | "
            f"{started.strftime('%m-%d %H:%M') if started else '-':<11} | "
            f"{updated.strftime('%m-%d %H:%M') if updated else '-':<11} | "
            f"{fmt_duration(r.duration_seconds):>6} | {_usd(r.total_cost):>7} | "
            f"{_usd(r.main_cost):>7} | {_usd(r.child_cost):>7}{pct} | {kids:>4} | "
            f"{fmt_tokens(r.input_tokens):>7} | {fmt_tokens(r.cache_tokens):>8} | "
            f"{fmt_tokens(r.output_tokens):>7} | {cache:>6} | {r.title}\n"
        )
