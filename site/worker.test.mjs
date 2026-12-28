// Installer routes with a stubbed `fetch`; no network.
import assert from "node:assert/strict";
import { beforeEach, mock, test } from "node:test";

import worker from "./worker.js";

const REPO_URL = "https://github.com/edudar-dev/agburn";
const LOOKUP_URL = "https://api.github.com/repos/edudar-dev/agburn/releases/latest";
const LATEST_INSTALLER_URL = REPO_URL + "/releases/latest/download/install.sh";

let logged;

beforeEach(() => {
  mock.restoreAll();
  logged = mock.method(console, "error", () => {});
});

async function requestInstaller(responses) {
  const requested = [];
  mock.method(globalThis, "fetch", async (url) => {
    requested.push(url);
    const reply = responses[url] ?? (() => new Response("missing", { status: 404 }));
    return reply();
  });
  const response = await worker.fetch(new Request("https://agburn.edudar.dev/install.sh"));
  return { response, requested };
}

const installer = () => new Response("#!/bin/sh\n");
const rateLimited = () => new Response("rate limited", { status: 403 });
const unreachable = () => {
  throw new Error("connection reset");
};

function loggedText() {
  return logged.mock.calls.map((call) => call.arguments.join(" ")).join("\n");
}

test("both home routes show the watch preview before the published installers", async () => {
  const fetch = mock.method(globalThis, "fetch", () => {
    throw new Error("unexpected network request");
  });
  for (const path of ["/", "/index.html"]) {
    const response = await worker.fetch(new Request("https://agburn.edudar.dev" + path));
    assert.equal(response.status, 200);
    const page = await response.text();
    assert.doesNotMatch(page, /<script|<link|<img|url\(|OpenCode|Gemini CLI/i);
    const preview = page.split("curl -fsSL")[0];
    assert.match(preview, /Unreleased/);
    assert.match(preview, /cargo run --locked -- --watch/);
    for (const view of ["Explorer", "Dashboard", "Table"]) {
      assert.match(preview, new RegExp('type="radio" name="view" value="' + view + '"'));
    }
    assert.match(preview, /Refactor billing export/);
    assert.match(preview, /gpt-5\.4-mini/);
    assert.match(preview, /Audit rounding/);
    assert.match(preview, /Check fixtures/);
    assert.match(preview, /70\.0%/);
  }
  assert.equal(fetch.mock.callCount(), 0);
});

test("serves the installer of the looked-up release", async () => {
  const tagged = REPO_URL + "/releases/download/v9.9.9/install.sh";
  const { response } = await requestInstaller({
    [LOOKUP_URL]: () => Response.json({ tag_name: "v9.9.9" }),
    [tagged]: installer,
  });

  assert.equal(response.status, 200);
  assert.equal(response.headers.get("x-agburn-release"), "v9.9.9");
  assert.equal(loggedText(), "");
});

for (const [failure, lookup] of [["a request error", unreachable], ["a non-OK response", rateLimited]]) {
  test(`serves the latest release's installer after ${failure}`, async () => {
    const { response, requested } = await requestInstaller({
      [LOOKUP_URL]: lookup,
      [LATEST_INSTALLER_URL]: installer,
    });

    assert.equal(response.status, 200);
    assert.equal(await response.text(), "#!/bin/sh\n");
    assert.deepEqual(requested, [LOOKUP_URL, LATEST_INSTALLER_URL]);
    assert.equal(response.headers.has("x-agburn-release"), false);
  });
}

test("logs the reason for a request error", async () => {
  await requestInstaller({ [LOOKUP_URL]: unreachable, [LATEST_INSTALLER_URL]: installer });

  assert.match(loggedText(), /connection reset/);
});

test("logs the status of a non-OK response", async () => {
  await requestInstaller({ [LOOKUP_URL]: rateLimited, [LATEST_INSTALLER_URL]: installer });

  assert.match(loggedText(), /403/);
});

test("logs a response without a tag name", async () => {
  await requestInstaller({
    [LOOKUP_URL]: () => Response.json({}),
    [LATEST_INSTALLER_URL]: installer,
  });

  assert.match(loggedText(), /tag_name/);
});

test("returns 502 when the latest installer cannot be fetched either", async () => {
  const { response } = await requestInstaller({ [LOOKUP_URL]: unreachable });

  assert.equal(response.status, 502);
});
