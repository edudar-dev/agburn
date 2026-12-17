"""CodeQL workflow triggers and skip decision; no network, `gh` is a stub."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

workflow = yaml.safe_load(Path(".github/workflows/codeql.yml").read_text())
CURRENT_SHA = "a" * 40
OLDER_SHA = "b" * 40


def decide(event, last_successful_sha="", gh_status=0):
    """Runs the gate script and returns (exit status, step outputs, gh arguments)."""
    step = workflow["jobs"]["changes"]["steps"][0]
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        stub = root / "gh"
        stub.write_text('#!/bin/sh\necho "$@" >> "$GH_LOG"\n'
                        'printf "%s\\n" "$LAST_SHA"\nexit "$GH_STATUS"\n')
        stub.chmod(0o755)
        env = dict(os.environ, PATH=f"{root}{os.pathsep}{os.environ['PATH']}",
                   GITHUB_EVENT_NAME=event, GITHUB_SHA=CURRENT_SHA,
                   GITHUB_REPOSITORY="example/repository",
                   GITHUB_OUTPUT=str(root / "output"), GH_LOG=str(root / "log"),
                   LAST_SHA=last_successful_sha, GH_STATUS=str(gh_status))
        status = subprocess.run(["bash", "-e", "-c", step["run"]], env=env).returncode
        output = root / "output"
        log = root / "log"
        return (status, output.read_text() if output.exists() else "",
                log.read_text() if log.exists() else "")


class CodeqlTests(unittest.TestCase):
    def test_runs_only_daily_and_on_request(self):
        # PyYAML reads the `on` key as the boolean True.
        triggers = workflow[True]
        self.assertEqual(set(triggers), {"schedule", "workflow_dispatch"})
        [schedule] = triggers["schedule"]
        self.assertEqual(schedule["cron"].split()[2:], ["*", "*", "*"])

    def test_analyzes_every_language(self):
        matrix = workflow["jobs"]["analyze"]["strategy"]["matrix"]
        self.assertEqual(matrix["language"], ["actions", "javascript-typescript", "python", "rust"])

    def test_analysis_waits_for_the_decision(self):
        job = workflow["jobs"]["analyze"]
        self.assertEqual(job["needs"], "changes")
        self.assertEqual(job["if"], "needs.changes.outputs.analyze == 'true'")

    def test_manual_run_analyzes_unchanged_commit(self):
        status, output, _ = decide("workflow_dispatch", CURRENT_SHA)
        self.assertEqual((status, output), (0, "analyze=true\n"))

    def test_scheduled_run_skips_unchanged_commit(self):
        status, output, _ = decide("schedule", CURRENT_SHA)
        self.assertEqual((status, output), (0, "analyze=false\n"))

    def test_scheduled_run_analyzes_changed_commit(self):
        status, output, _ = decide("schedule", OLDER_SHA)
        self.assertEqual((status, output), (0, "analyze=true\n"))

    def test_scheduled_run_analyzes_without_an_earlier_success(self):
        status, output, _ = decide("schedule")
        self.assertEqual((status, output), (0, "analyze=true\n"))

    def test_scheduled_run_compares_successful_runs_on_main(self):
        _, _, arguments = decide("schedule", CURRENT_SHA)
        self.assertIn("actions/workflows/codeql.yml/runs?branch=main&status=success", arguments)

    def test_failed_lookup_fails_the_run(self):
        status, output, _ = decide("schedule", gh_status=1)
        self.assertNotEqual(status, 0)
        self.assertEqual(output, "")


if __name__ == "__main__":
    unittest.main()
