"""Reject unsafe registry publishing before any channel uploads."""
import base64
import json
import os
import re
import subprocess
import urllib.error
import urllib.request


def version(tag):
    if not re.fullmatch(r"v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)", tag):
        raise ValueError(f"Expected stable version, got {tag!r}")
    return tuple(map(int, tag.removeprefix("v").split(".")))


def validate(tag, release, channel, dry_run, npm_tag, latest=None, formula=None):
    selected = version(tag)
    if release["tag_name"] != tag or release["draft"] or release["prerelease"]:
        raise ValueError("Release must exist, be published, and be stable")
    if channel in ("all", "npm"):
        if not re.fullmatch(r"[a-z][a-z0-9-]*", npm_tag):
            raise ValueError("Use an npm dist-tag such as latest or backfill")
        if latest and selected < version(latest) and npm_tag == "latest":
            raise ValueError("Older npm releases require a non-default dist-tag")
    if channel in ("all", "homebrew") and not dry_run:
        current = re.search(r'^\s*version\s+"([^"]+)"', formula, re.M)
        if not current:
            raise ValueError("Cannot determine current Homebrew formula version")
        if selected < version(current[1]):
            raise ValueError("Refusing to downgrade Homebrew")


def github(path):
    return json.loads(subprocess.check_output(["gh", "api", path], text=True))


def main():
    tag = os.environ["RELEASE_TAG"]
    version(tag)  # Validate before constructing the release API path.
    channel = os.environ["CHANNEL"]
    dry_run = os.environ["DRY_RUN"] == "true"
    release = github(f"repos/{os.environ['GITHUB_REPOSITORY']}/releases/tags/{tag}")
    latest, formula = None, None
    if channel in ("all", "npm"):
        for suffix in ("", "-darwin-arm64", "-darwin-x64", "-linux-arm64", "-linux-x64", "-win32-x64"):
            try:
                url = f"https://registry.npmjs.org/@edudar.dev%2fagburn{suffix}"
                with urllib.request.urlopen(url, timeout=30) as response:
                    candidate = json.load(response).get("dist-tags", {}).get("latest")
                if candidate and (latest is None or version(candidate) > version(latest)):
                    latest = candidate
            except urllib.error.HTTPError as error:
                if error.code != 404:
                    raise
    if channel in ("all", "homebrew") and not dry_run:
        result = github("repos/edudar-dev/homebrew-agburn/contents/Formula/agburn.rb")
        formula = base64.b64decode(result["content"]).decode()
    validate(tag, release, channel, dry_run, os.environ["NPM_TAG"], latest, formula)
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        output.write(f"version={tag}\n")


if __name__ == "__main__":
    main()
