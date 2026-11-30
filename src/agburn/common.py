"""Shared types and helpers."""

from __future__ import annotations

import datetime as dt
import re
from dataclasses import dataclass, field

UUID_RE = r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
SESSION_ID_RE = re.compile(rf"({UUID_RE}|agent-[0-9a-zA-Z_-]+)")

AGENTS = ("claude", "codex", "antigravity")


def parse_ts(value: object) -> dt.datetime | None:
    """Parse an ISO-8601 string into an aware datetime (naive values are UTC)."""
    if not isinstance(value, str) or not value:
        return None
    s = value.strip().replace("Z", "+00:00")
    # Python < 3.11 only accepts 3- or 6-digit fractions; normalize to 6.
    s = re.sub(r"\.(\d+)", lambda m: "." + m.group(1)[:6].ljust(6, "0"), s, count=1)
    try:
        d = dt.datetime.fromisoformat(s)
    except ValueError:
        return None
    return d if d.tzinfo else d.replace(tzinfo=dt.timezone.utc)


@dataclass
class Metadata:
    """Titles, activity spans and parent links gathered from local agent files."""

    titles: dict[str, str] = field(default_factory=dict)
    starts: dict[str, dt.datetime] = field(default_factory=dict)
    ends: dict[str, dt.datetime] = field(default_factory=dict)
    parents: dict[str, str] = field(default_factory=dict)

    def span(self, sid: str, start: dt.datetime | None, end: dt.datetime | None) -> None:
        if start and (sid not in self.starts or start < self.starts[sid]):
            self.starts[sid] = start
        if end and (sid not in self.ends or end > self.ends[sid]):
            self.ends[sid] = end

    def set_title(self, sid: str, title: str, *, overwrite: bool = True) -> None:
        if title and (overwrite or sid not in self.titles):
            self.titles[sid] = title

    def merge(self, other: Metadata) -> None:
        self.titles.update(other.titles)
        self.parents.update(other.parents)
        for sid, s in other.starts.items():
            self.span(sid, s, None)
        for sid, e in other.ends.items():
            self.span(sid, None, e)

    def root_of(self, sid: str) -> str:
        seen = set()
        while sid in self.parents and sid not in seen:
            seen.add(sid)
            sid = self.parents[sid]
        return sid
