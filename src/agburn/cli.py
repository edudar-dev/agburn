"""Command-line entry point."""

from __future__ import annotations

import argparse
import datetime as dt
import sys
import time
from pathlib import Path

from . import __version__, pricing, render
from .aggregate import Row, build_rows, select
from .common import AGENTS, Metadata
from .providers import PROVIDERS

DEFAULT_LIMIT = 15


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    ap = argparse.ArgumentParser(
        prog="agburn",
        description="Show cost and token usage per AI coding-agent session (Claude Code, Codex, Antigravity).",
    )
    ap.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    ap.add_argument("-n", "--limit", type=int, default=None,
                    help=f"max sessions to show (default: {DEFAULT_LIMIT}, or all when a time window is set)")
    window = ap.add_mutually_exclusive_group()
    window.add_argument("--today", action="store_true", help="only sessions active today")
    window.add_argument("--since", type=_date, metavar="YYYY-MM-DD", help="only sessions active since this date")
    window.add_argument("--now", action="store_true", help="only sessions active from launch onward (for --watch)")
    ap.add_argument("-a", "--agent", choices=[*AGENTS, "all"], default="all")
    ap.add_argument("-p", "--pct", "--percent", dest="show_pct", action="store_true",
                    help="show each session's share of the displayed total (requires -a)")
    ap.add_argument("-f", "--format", "--output", dest="output_format",
                    choices=["pretty", "csv", "json", "jsonl"], default="pretty")
    ap.add_argument("-w", "--watch", action="store_true", help="refresh continuously")
    ap.add_argument("-i", "--interval", type=int, default=60, help="refresh interval in seconds (default: 60)")
    args = ap.parse_args(argv)

    if args.interval < 1:
        ap.error("--interval must be at least 1 second")
    if args.limit is not None and args.limit < 1:
        ap.error("--limit must be at least 1")
    if args.show_pct and args.agent == "all":
        ap.error("--pct requires filtering to a specific agent (e.g. -a claude)")
    if args.watch and args.output_format == "json":
        ap.error("--watch with --format json is not a valid JSON stream; use jsonl or csv")
    return args


def _date(s: str) -> dt.datetime:
    try:
        return dt.datetime.strptime(s, "%Y-%m-%d").astimezone()
    except ValueError:
        raise argparse.ArgumentTypeError(f"invalid date {s!r}, expected YYYY-MM-DD") from None


def cutoff_for(args: argparse.Namespace, launched: dt.datetime) -> dt.datetime | None:
    if args.now:
        return launched
    if args.today:
        return launched.replace(hour=0, minute=0, second=0, microsecond=0)
    return args.since


def collect(args: argparse.Namespace, cutoff: dt.datetime | None, home: Path) -> list[Row]:
    names = AGENTS if args.agent == "all" else (args.agent,)
    meta = Metadata()
    for name in names:
        meta.merge(PROVIDERS[name](home, cutoff))
    rows = build_rows(pricing.sessions(), meta, args.agent)
    limit = args.limit if args.limit is not None else (None if cutoff else DEFAULT_LIMIT)
    return select(rows, cutoff, limit)


def emit(rows: list[Row], args: argparse.Namespace, first: bool) -> None:
    out = sys.stdout
    if args.output_format == "json":
        render.render_json(rows, out, args.show_pct)
    elif args.output_format == "jsonl":
        render.render_jsonl(rows, out, args.show_pct)
    elif args.output_format == "csv":
        render.render_csv(rows, out, args.show_pct, header=first)
    else:
        render.render_pretty(rows, out, args.show_pct)
    out.flush()


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    launched = dt.datetime.now().astimezone()
    cutoff = cutoff_for(args, launched)
    home = Path.home()

    if not args.watch:
        try:
            emit(collect(args, cutoff, home), args, first=True)
        except pricing.PricingError as e:
            print(f"agburn: {e}", file=sys.stderr)
            return 1
        return 0

    alt_screen = args.output_format == "pretty" and sys.stdout.isatty()
    first = True
    try:
        if alt_screen:
            sys.stdout.write("\033[?1049h")
        while True:
            try:
                rows = collect(args, cutoff, home)
                error = None
            except pricing.PricingError as e:
                rows, error = None, str(e)
            if args.output_format == "pretty":
                if alt_screen:
                    sys.stdout.write("\033[H\033[2J\033[3J")
                note = f" (since {launched:%H:%M:%S})" if args.now else ""
                print(f"last refreshed: {dt.datetime.now().astimezone():%H:%M:%S %Z}{note}"
                      f" | every {args.interval}s — Ctrl+C to stop")
            if error:
                print(f"agburn: {error}", file=sys.stderr)
            elif rows is not None:
                emit(rows, args, first)
                first = False
            time.sleep(args.interval)
    except KeyboardInterrupt:
        pass
    finally:
        if alt_screen:
            sys.stdout.write("\033[?1049l")
            sys.stdout.flush()
    if args.output_format == "pretty":
        print("Stopped.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
