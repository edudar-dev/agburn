// Installer routes with a stubbed `fetch`; no network.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { beforeEach, mock, test } from "node:test";

import { edition } from "./edition.js";
import { ICON } from "./icon.js";
import { subagentCost, RECEIPTS, SESSIONS, totalCost, usd } from "./sample.js";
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

async function homePage(path = "/", lookup = unreachable) {
  mock.method(globalThis, "fetch", async () => lookup());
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

  assert.doesNotMatch(preview.replace(/<[^>]+>/g, ""), /\b(?:children|kids)\b/i);
  assert.match(preview, /Subagents 2 →<\/i><\/label><\/dt><dd>\$4\.000<\/dd>/);
  assert.match(preview, /<span>Subagent<\/span>.*<span class="wide">Share<\/span>/);
  for (const view of ["explorer", "dashboard", "table"]) assert.match(preview, new RegExp(`for="view-${view}"`));
  for (const { title, subagents } of SESSIONS) {
    assert.ok(preview.includes(title), title);
    for (const subagent of subagents) assert.ok(preview.includes(subagent.title), subagent.title);
  }
});

test("the page links to the latest release, or leaves out the version when GitHub names no tag", async () => {
  const version = /<a class="version" href="([^"]+)">([^<]+)</;
  const [, href, tag] = (await homePage("/", redirectTo(TAGGED_URL + "install.sh"))).match(version);

  assert.deepEqual([href, tag], [REPO_URL + "/releases/tag/v9.9.9", "v9.9.9"]);
  assert.doesNotMatch(await homePage(), version);
});

test("the install picker offers every channel", async () => {
  const page = await homePage();

  for (const command of [
    "curl -fsSL https://agburn.edudar.dev/install.sh | sh", "irm https://agburn.edudar.dev/install.ps1 | iex",
    "brew install edudar-dev/agburn/agburn", "npm install -g @edudar.dev/agburn", "bun add -g @edudar.dev/agburn",
    "uv tool install agburn", "pip install agburn", "shasum -a 256 --ignore-missing -c SHA256SUMS.txt",
  ]) assert.ok(page.includes(`<pre><code>${command}</code></pre>`), command);
});

test("the page links to README sections that exist", async () => {
  const readme = readFileSync(new URL("../README.md", import.meta.url), "utf8");
  const anchors = Array.from(readme.matchAll(/^#+ (.+)$/gm), ([, heading]) =>
    heading.toLowerCase().replace(/[^\w\s-]/g, "").replaceAll(" ", "-"));

  assert.match(await homePage(), /#data-sources--privacy"/);
  assert.ok(anchors.includes("data-sources--privacy"));
});

test("the layout numbers its index and gives each row its sections", () => {
  const page = edition({
    name: "sample", hue: 35, icon: "<svg></svg>", favicon: "data:,", tagline: "a tagline", description: "", banner: "",
    links: "", index: [["first", "First"], ["second", "Second"]],
    rows: [{ content: '<section id="first"></section>' }, { id: "second", content: "<section></section>" }],
    gutter: (position, count) => `<i>${position + 1} of ${count}</i>`, footer: "",
  });

  assert.match(page, /<title>sample: a tagline<\/title>/);
  assert.match(page, /href="#first"><b>01<\/b> First</);
  assert.match(page, /href="#second"><b>02<\/b> Second</);
  assert.match(page, /<div class="row">\s*<i>1 of 2<\/i>\s*<section id="first">/);
  assert.match(page, /<div class="row" id="second">/);
});

test("every index entry on the page leads to a section", async () => {
  const page = await homePage();
  const entries = Array.from(page.matchAll(/<a href="#([^"]+)"><b>/g), ([, id]) => id);

  assert.deepEqual(entries, ["how", "watch", "install", "quick-start", "platforms"]);
  for (const id of entries) assert.match(page, new RegExp(` id="${id}"`));
});

test("every label on the page names a control, and no id repeats", async () => {
  const page = await homePage();
  const ids = Array.from(page.matchAll(/\sid="([^"]+)"/g), ([, id]) => id);

  assert.equal(new Set(ids).size, ids.length);
  for (const [, target] of page.matchAll(/<label[^>]*for="([^"]+)"/g)) assert.ok(ids.includes(target), target);
});

test("each agent has a receipt that itemizes its subagents", async () => {
  const page = await homePage();

  assert.deepEqual(RECEIPTS.map(({ agent }) => agent), ["codex", "claude", "antigravity"]);
  for (const session of RECEIPTS) {
    assert.ok(page.includes(`for="receipt-${session.agent}"`), session.agent);
    const [, receipt] = page.match(new RegExp(`<div class="receipt" data-session="${session.agent}">(.*?)</section>`, "s"));
    const [itemized] = receipt.split('<i class="barcode">');
    for (const { title, cost } of session.subagents) {
      assert.ok(itemized.includes(`<dt>${title}</dt><dd>${usd(cost)}</dd>`), title);
    }
    assert.ok(itemized.includes(`<dt>Total</dt><dd>${usd(totalCost(session))}</dd>`), session.agent);
  }
});

test("the banner shows one flame and price tag per session in the picked tree", async () => {
  const [, scene] = (await homePage()).match(/<svg class="scene"(.*?)<\/svg>/s);
  const trees = scene.split('<g data-session="').slice(1);

  assert.deepEqual(trees.map((tree) => tree.slice(0, tree.indexOf('"'))), RECEIPTS.map(({ agent }) => agent));
  assert.deepEqual(
    trees.map((tree) => tree.split('class="small"').length - 1),
    RECEIPTS.map(({ subagents }) => subagents.length),
  );
});

test("the sample's breakdowns add up to its totals", () => {
  assert.equal(SESSIONS.reduce((sum, session) => sum + totalCost(session), 0), 20);
  for (const session of SESSIONS.filter(({ models }) => models)) {
    assert.equal(session.models.reduce((sum, [, cost]) => sum + cost, 0), totalCost(session));
    assert.equal(session.subagents.reduce((sum, { share }) => sum + Number.parseFloat(share), 0), 100);
    assert.equal(subagentCost(session), 4);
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

test("caches only GitHub's successes and redirects at the edge", async () => {
  const options = [];
  mock.method(globalThis, "fetch", async (url, init) => {
    options.push(init.cf);
    return init.redirect === "manual" ? redirectTo(TAGGED_URL + "install.sh")() : installer();
  });

  await worker.fetch(new Request("https://agburn.edudar.dev/install.sh"));

  const edgeCache = { cacheEverything: true, cacheTtlByStatus: { "200-399": 300, "400-599": -1 } };
  assert.deepEqual(options, [edgeCache, edgeCache]);
});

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
