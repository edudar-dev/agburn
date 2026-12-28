"""Synthetic registry preflight and workflow routing checks; no network or uploads."""
import runpy
import re
import shutil
import unittest
import os
import subprocess
import tempfile
import urllib.error
from unittest.mock import patch
from pathlib import Path

import yaml

main = runpy.run_path(str(Path(__file__).with_name("validate-release.py")))["main"]
validate = main.__globals__["validate"]
workflow = yaml.safe_load(Path(".github/workflows/release.yml").read_text())


class ReleaseTests(unittest.TestCase):
    def test_explorer_image_resolves_in_release_archives(self):
        steps = workflow["jobs"]["build"]["steps"]
        stage = next(step["run"] for step in steps if step.get("name") == "Stage release files")
        image = Path("docs/watch-explorer.svg")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for source in map(Path, ["README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", image]):
                (root / source).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(source, root / source)
            binary = root / "target/test/release/agburn"
            binary.parent.mkdir(parents=True)
            binary.touch()
            script = stage.replace("${{ matrix.rust_target }}", "test")
            script = script.replace("${{ matrix.target }}", "test").replace("${{ matrix.exe_ext }}", "")
            subprocess.run(["bash", "-c", script], cwd=root, check=True)
            for kind in ("gztar", "zip"):
                with self.subTest(kind=kind):
                    archive = shutil.make_archive(str(root / kind), kind, root / "dist/test")
                    extracted = root / f"extracted-{kind}"
                    shutil.unpack_archive(archive, extracted)
                    readme = extracted / "README.md"
                    links = re.findall(r"!\[[^\]]*\]\(([^)]+)\)", readme.read_text())
                    self.assertIn(image.as_posix(), links)
                    self.assertEqual((readme.parent / image).read_bytes(), image.read_bytes())

    def test_release_guards(self):
        release = dict(tag_name="v0.2.0", draft=False, prerelease=False)
        validate("v0.2.0", release, "all", False, "latest", "0.2.0", 'version "0.2.0"')
        for changes in ({"draft": True}, {"prerelease": True}, {"tag_name": "missing"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                validate("v0.2.0", release | changes, "pypi", False, "latest")
        with self.assertRaises(ValueError):
            validate("v0.2.0-rc.1", release, "pypi", False, "latest")
        for channel, npm_tag, dry_run in [("npm", "latest", False), ("homebrew", "backfill", False)]:
            with self.subTest(channel=channel), self.assertRaises(ValueError):
                validate("v0.2.0", release, channel, dry_run, npm_tag, "0.3.0", 'version "0.3.0"')
        validate("v0.2.0", release, "npm", False, "backfill", "0.3.0")
        validate("v0.2.0", release, "homebrew", True, "latest")

    def test_main_api_failures_and_bootstrap(self):
        release = dict(tag_name="v0.2.0", draft=False, prerelease=False)
        env = dict(RELEASE_TAG="v0.2.0", CHANNEL="npm", DRY_RUN="true",
                   NPM_TAG="latest", GITHUB_REPOSITORY="edudar-dev/agburn")
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "output"
            env["GITHUB_OUTPUT"] = str(output)
            errors = [urllib.error.HTTPError("url", code, "error", {}, None) for code in (404, 403)]
            errors.append(urllib.error.URLError("offline"))
            for error in errors:
                output.unlink(missing_ok=True)
                with patch.dict(os.environ, env), patch.dict(main.__globals__, github=lambda path: release):
                    with patch("urllib.request.urlopen", side_effect=error) as request:
                        if getattr(error, "code", None) == 404:
                            main()
                            self.assertEqual(output.read_text(), "version=v0.2.0\n")
                            self.assertEqual(request.call_count, 6)
                        else:
                            with self.assertRaises(type(error)):
                                main()
                            self.assertFalse(output.exists())
            output.unlink(missing_ok=True)
            with patch.dict(os.environ, env), patch.dict(main.__globals__, github=lambda path: release | {"draft": True}):
                with patch("urllib.request.urlopen", side_effect=errors[0]), self.assertRaises(ValueError):
                    main()
                self.assertFalse(output.exists())
            with patch.dict(os.environ, env), patch("subprocess.check_output", side_effect=subprocess.CalledProcessError(1, "gh")):
                with patch("urllib.request.urlopen") as request, self.assertRaises(subprocess.CalledProcessError):
                    main()
                request.assert_not_called()
                self.assertFalse(output.exists())

    def test_pypi_upload_runs_at_top_level_only_for_real_uploads(self):
        job = workflow["jobs"]["publish-pypi"]
        steps = job["steps"]
        builders = [step for step in steps if step.get("uses", "").startswith(
            "edudar-dev/cli-pack/actions/publish-pypi@")]
        uploaders = [step for step in steps if step.get("uses") ==
                     "pypa/gh-action-pypi-publish@release/v1"]
        self.assertEqual(len(builders), 1)
        self.assertEqual(len(uploaders), 1)
        builder, uploader = builders[0], uploaders[0]
        self.assertLess(steps.index(builder), steps.index(uploader))
        self.assertEqual(job["permissions"]["id-token"], "write")
        self.assertEqual(builder["with"]["dry-run"], True)
        self.assertEqual(builder["with"]["version"], "${{ needs.registry.outputs.version }}")
        self.assertEqual(uploader["with"]["packages-dir"], "${{ runner.temp }}/cli-pack-wheels")
        for event, dry_run, expected in [("push", False, True),
                                         ("workflow_dispatch", True, False),
                                         ("workflow_dispatch", False, True)]:
            expression = uploader["if"].replace("github.event_name", repr(event))
            expression = expression.replace("inputs.dry_run", str(dry_run))
            expression = expression.replace("!", " not ")
            expression = expression.replace("&&", " and ").replace("||", " or ")
            self.assertEqual(eval(expression, {"__builtins__": {}}), expected)

    def test_workflow_routes(self):
        jobs = workflow["jobs"]
        self.assertEqual(jobs["publish"]["needs"], ["build", "test-packaging"])
        self.assertEqual(jobs["publish"]["if"], "github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')")
        inputs = workflow[True]["workflow_dispatch"]["inputs"]
        self.assertEqual(inputs["channel"]["options"], ["all", "npm", "pypi", "homebrew"])
        # Evaluate the actual job expressions across events and dependency results.
        def evaluate(expression, event, tag, channel, result="skipped", cancelled=False):
            expression = expression.replace("always()", "True").replace("!cancelled()", str(not cancelled))
            values = {"github.event_name": event, "inputs.release_tag": tag,
                      "inputs.channel": channel, "needs.publish.result": result,
                      "needs.registry.result": result}
            for name, value in values.items():
                expression = expression.replace(name, repr(value))
            return eval(expression.replace("&&", " and ").replace("||", " or "), {"__builtins__": {}})
        for event, tag in [("push", ""), ("workflow_dispatch", ""), ("workflow_dispatch", "v0.2.0")]:
            building = not tag
            for job in ("build", "test-packaging"):
                self.assertEqual(evaluate(jobs[job]["if"], event, tag, "all"), building)
            for result in ("success", "skipped", "failure", "cancelled"):
                expected = result == "success" or (bool(tag) and result == "skipped")
                self.assertEqual(evaluate(jobs["registry"]["if"], event, tag, "all", result), expected)
            self.assertFalse(evaluate(jobs["registry"]["if"], event, tag, "all", "success", cancelled=True))
            for channel in inputs["channel"]["options"]:
                for target in ("npm", "pypi", "homebrew"):
                    job = jobs[f"publish-{target}"]
                    self.assertEqual(job["needs"], "registry")
                    expected = event == "push" or channel in ("all", target)
                    self.assertEqual(evaluate(job["if"], event, tag, channel, "success"), expected)
                    for blocked in ("failure", "skipped", "cancelled"):
                        self.assertFalse(evaluate(job["if"], event, tag, channel, blocked))
                    self.assertFalse(evaluate(job["if"], event, tag, channel, "success", cancelled=True))
                    if target != "pypi":
                        action = job["steps"][-1]["with"]
                        self.assertEqual(action["dry-run"], "${{ inputs.dry_run || false }}")
                        self.assertEqual(action["version"], "${{ needs.registry.outputs.version }}")


if __name__ == "__main__":
    unittest.main()
