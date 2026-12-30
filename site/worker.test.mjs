// Installer routes with a stubbed `fetch`; no network.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { beforeEach, mock, test } from "node:test";

import { edition } from "./edition.js";
import { ICON } from "./icon.js";
import { childCost, SESSIONS, totalCost } from "./sample.js";
import worker from "./worker.js";

const REPO_URL = "https://github.com/edudar-dev/agburn";
const LATEST_URL = REPO_URL + "/releases/latest/download/";
const TAGGED_URL = REPO_URL + "/releases/download/v9.9.9/";

let logged;

beforeEach(() => {
  mock.restoreAll();
  logged = mock.method(console, "error", () => {});
});

// `lookup` answers the request that must not follow GitHub's redirect to the tagged asset.
async function requestInstaller({ file = "install.sh", lookup, downloads = {} }) {
  const requested = [];
  mock.method(globalThis, "fetch", async (url, { redirect } = {}) => {
    requested.push(url);
    if (redirect === "manual") return lookup();
    return (downloads[url] ?? missing)();
  });
  const response = await worker.fetch(new Request("https://agburn.edudar.dev/" + file));
  return { response, requested };
}

const installer = () => new Response("#!/bin/sh\n");
const missing = () => new Response("missing", { status: 404 });
const redirectTo = (location) => () => new Response(null, { status: 302, headers: { location } });
const unreachable = () => {
  throw new Error("connection reset");
};

function loggedText() {
  return logged.mock.calls.map((call) => call.arguments.join(" ")).join("\n");
}

async function homePage(path = "/") {
  mock.method(globalThis, "fetch", unreachable);
  const response = await worker.fetch(new Request("https://agburn.edudar.dev" + path));
  assert.equal(response.status, 200);
  return response.text();
}

test("both home routes serve the same page", async () => {
  assert.equal(await homePage("/index.html"), await homePage("/"));
});

test("the page runs no script and loads nothing from other hosts", async () => {
  const page = await homePage();

  assert.doesNotMatch(page, /<script|<img|<iframe|@import|\son\w+=/i);
  assert.doesNotMatch(page, /(?:src|<link[^>]*href)="(?!data:)/);
  assert.doesNotMatch(page, /url\((?!#)/);
});

test("the watch preview offers every view, session and subagent before the installers", async () => {
  const [preview] = (await homePage()).split("curl -fsSL");

  for (const view of ["explorer", "dashboard", "table"]) assert.match(preview, new RegExp(`for="view-${view}"`));
  for (const { title, children } of SESSIONS) {
    assert.ok(preview.includes(title), title);
    for (const child of children) assert.ok(preview.includes(child.title), child.title);
  }
  assert.match(preview, /agburn --watch/);
});

test("the layout numbers its index and gives each row its sections", () => {
  const page = edition({
    name: "sample", hue: 35, icon: "<svg></svg>", favicon: "data:,", tagline: "a tagline", description: "", banner: "",
    links: "", index: [["first", "First"], ["second", "Second"]],
    rows: [{ content: '<section id="first"></section>' }, { id: "second", content: "<section></section>" }], footer: "",
  });

  assert.match(page, /<title>sample: a tagline<\/title>/);
  assert.match(page, /href="#first"><b>01<\/b> First</);
  assert.match(page, /href="#second"><b>02<\/b> Second</);
  assert.match(page, /<div class="row">\s*<section id="first">/);
  assert.match(page, /<div class="row" id="second">/);
});

test("every label on the page names a control, and no id repeats", async () => {
  const page = await homePage();
  const ids = Array.from(page.matchAll(/\sid="([^"]+)"/g), ([, id]) => id);

  assert.equal(new Set(ids).size, ids.length);
  for (const [, target] of page.matchAll(/<label[^>]*for="([^"]+)"/g)) assert.ok(ids.includes(target), target);
});

test("the sample's breakdowns add up to its totals", () => {
  assert.equal(SESSIONS.reduce((sum, session) => sum + totalCost(session), 0), 20);
  for (const session of SESSIONS.filter(({ models }) => models)) {
    assert.equal(session.models.reduce((sum, [, cost]) => sum + cost, 0), totalCost(session));
    assert.equal(session.children.reduce((sum, { share }) => sum + Number.parseFloat(share), 0), 100);
    assert.equal(childCost(session), 4);
  }
});

const ICONS = new URL("../assets/icons/", import.meta.url);
const shapes = (svg) => Array.from(svg.matchAll(/<(?:rect|polygon)[^>]*>/g), ([shape]) => shape);

test("the inlined icon has the shapes of the icon file", () => {
  assert.deepEqual(shapes(ICON), shapes(readFileSync(new URL("agburn.svg", ICONS), "utf8")));
});

test("every icon file is a standalone SVG in the brand's colors", () => {
  const brand = ["#341912", "#E09582", "#F3E9E6"];
  for (const file of readdirSync(ICONS)) {
    const svg = readFileSync(new URL(file, ICONS), "utf8");
    assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/, file);
    for (const [color] of svg.matchAll(/#[0-9A-Fa-f]{6}/g)) assert.ok(brand.includes(color), file + " " + color);
  }
});

for (const file of ["install.sh", "install.ps1"]) {
  test(`serves ${file} of the release that GitHub's latest download names`, async () => {
    const tagged = TAGGED_URL + file;
    const { response, requested } = await requestInstaller({
      file, lookup: redirectTo(tagged), downloads: { [tagged]: installer },
    });

    assert.equal(response.status, 200);
    assert.equal(await response.text(), "#!/bin/sh\n");
    assert.equal(response.headers.get("x-agburn-release"), "v9.9.9");
    assert.equal(response.headers.get("cache-control"), "public, max-age=300");
    assert.deepEqual(requested, [LATEST_URL + file, tagged]);
    assert.equal(loggedText(), "");
  });
}

for (const [failure, lookup, reason] of [
  ["a request error", unreachable, /connection reset/],
  ["a response without a redirect", missing, /HTTP 404/],
  ["a redirect to another repository", redirectTo("https://github.com/other/agburn/releases/download/v1.0.0/install.sh"), /HTTP 302/],
  ["a malformed tag", redirectTo(REPO_URL + "/releases/download/nightly/install.sh"), /HTTP 302/],
]) {
  test(`follows the latest download and logs the reason after ${failure}`, async () => {
    const latest = LATEST_URL + "install.sh";
    const { response, requested } = await requestInstaller({ lookup, downloads: { [latest]: installer } });

    assert.equal(response.status, 200);
    assert.deepEqual(requested, [latest, latest]);
    assert.equal(response.headers.has("x-agburn-release"), false);
    assert.match(loggedText(), reason);
  });
}

for (const [failure, download] of [["is missing", missing], ["cannot be reached", unreachable]]) {
  test(`returns an uncached 502 that names the release when its installer ${failure}`, async () => {
    const tagged = TAGGED_URL + "install.sh";
    const { response } = await requestInstaller({ lookup: redirectTo(tagged), downloads: { [tagged]: download } });

    assert.equal(response.status, 502);
    assert.equal(response.headers.get("cache-control"), "no-store");
    assert.equal(response.headers.get("x-agburn-release"), "v9.9.9");
  });
}

test("returns 502 without a release name when GitHub cannot be reached", async () => {
  const { response } = await requestInstaller({ lookup: unreachable });

  assert.equal(response.status, 502);
  assert.equal(response.headers.has("x-agburn-release"), false);
});

test("returns an uncached 404 for an unknown path", async () => {
  const response = await worker.fetch(new Request("https://agburn.edudar.dev/unknown"));

  assert.equal(response.status, 404);
  assert.equal(response.headers.get("cache-control"), "no-store");
});
