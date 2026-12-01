"""Synthetic cost display contracts, including the approved P00 precision change."""

import csv
import io
import json

import pytest
from conftest import CLAUDE_ID, CLAUDE_SUB
from test_reference_baseline import parity_run as parity_run


@pytest.mark.parametrize(("main", "child", "displayed"), [
    (0.0049999, 0, ["$0.005", "$0.005", "$0.00"]),
    (0, 0.0049999, ["$0.005", "$0.00", "$0.005"]),
    (0.0049999, 0.0049999, ["$0.01", "$0.005", "$0.005"]),
    (1.23456, 0, ["$1.235", "$1.235", "$0.00"]),
    (0.0014999, 0, ["$0.002", "$0.002", "$0.00"]),
    (12.5, 0, ["$12.50", "$12.50", "$0.00"]),
    (0, 0, ["$0.00", "$0.00", "$0.00"]),
    (-0.0049999, 0, ["$-0.005", "$-0.005", "$0.00"]),
])
def test_pretty_costs_use_up_to_three_decimals_with_two_minimum(
    parity_run, main, child, displayed,
):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": CLAUDE_ID, "cost": main},
                {"sessionId": CLAUDE_SUB, "cost": child}]
    output = run("-a", "claude")
    cells = [cell.strip() for cell in output.splitlines()[2].split("|")]
    assert cells[5:8] == displayed


@pytest.mark.parametrize("output_format", ["json", "jsonl", "csv"])
def test_reference_structured_costs_retain_six_decimal_rounding(parity_run, output_format):
    run, _, usage = parity_run
    usage[:] = [{"sessionId": CLAUDE_ID, "cost": 0.0049999},
                {"sessionId": CLAUDE_SUB, "cost": 0.0049999}]
    output = run("-a", "claude", "-f", output_format)
    if output_format == "csv":
        rows = list(csv.DictReader(io.StringIO(output)))
        expected = ["0.01", "0.005", "0.005"]
    else:
        rows = json.loads(output) if output_format == "json" else [
            json.loads(line) for line in output.splitlines()]
        expected = [0.01, 0.005, 0.005]
    assert [[row[field] for field in ("total_cost", "main_cost", "child_cost")]
            for row in rows] == [expected]
