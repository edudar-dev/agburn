import datetime as dt

from agburn.common import Metadata, parse_ts


def test_parse_ts_formats():
    a = parse_ts("2026-11-30T09:00:00Z")
    b = parse_ts("2026-11-30T09:00:00.5Z")
    c = parse_ts("2026-11-30T10:00:00.1234567+01:00")
    assert a and b and c
    assert a < b
    assert c == a + dt.timedelta(microseconds=123456)
    assert parse_ts("2026-11-30T09:00:00").tzinfo == dt.timezone.utc
    assert parse_ts("nope") is None and parse_ts(None) is None and parse_ts("") is None


def test_root_of_handles_cycles():
    m = Metadata(parents={"a": "b", "b": "a", "c": "a"})
    assert m.root_of("c") in {"a", "b"}
    assert m.root_of("z") == "z"
