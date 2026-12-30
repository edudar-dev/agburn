import { FAVICON, ICON } from "./icon.js";

const RELEASES = "https://github.com/edudar-dev/agburn/releases";
const CACHE_SECONDS = 300;
const CACHED = { "cache-control": `public, max-age=${CACHE_SECONDS}` };
const UNCACHED = { "cache-control": "no-store" };
const EDGE_CACHE = { cf: { cacheTtl: CACHE_SECONDS, cacheEverything: true } };
const TAGGED_DOWNLOAD = /^\/download\/(v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\//;
const PAGE_PATHS = new Set(["/", "/index.html"]);
const INSTALLER_PATHS = new Set(["/install.sh", "/install.ps1"]);
const PREVIEW = `
    <section class="watch">
      <h2>Interactive watch <small>Sample data</small></h2>
      <fieldset>
        <legend>Report view</legend>
        <div class="views">
          <label><input type="radio" name="view" value="Explorer" checked>1 Explorer</label>
          <label><input type="radio" name="view" value="Dashboard">2 Dashboard</label>
          <label><input type="radio" name="view" value="Table">3 Table</label>
        </div>
        <div class="panel explorer">
          <div>
            <h3>Sessions</h3>
            <div class="selected"><span>› Refactor billing export</span><b>$12.00</b></div>
            <div><span>Review API changes</span><b>$6.00</b></div>
            <div><span>Fix flaky test</span><b>$2.00</b></div>
            <h3>→ Children · $4.00</h3>
            <div><span>Audit rounding</span><span>75.0% &nbsp; $3.00</span></div>
            <div><span>Check fixtures</span><span>25.0% &nbsp; $1.00</span></div>
          </div>
          <div class="inspector">
            <h3>codex · 3f9c2a1b</h3>
            <div><span>Main</span><span>$8.00</span></div>
            <div><span>Child · 2 sessions</span><span>$4.00</span></div>
            <h3>Models · Whole session</h3>
            <div><span>gpt-5.4</span><span class="cost">$8.00</span></div>
            <div><span>gpt-5.4-mini</span><span class="cost half">$4.00</span></div>
            <div class="tokens">100k input · 900k cache · 28k output</div>
          </div>
        </div>
        <div class="panel dashboard">
          <div>
            <h3>3 sessions · $20.00</h3>
            <div><span>claude</span><span>30.0% &nbsp; $6.00</span></div>
            <div><span>codex</span><span>70.0% &nbsp; $14.00</span></div>
          </div>
          <div>
            <h3>Sessions by last update</h3>
            <div class="selected"><span>› Refactor billing export</span><b>$12.00</b></div>
            <div><span>Review API changes</span><b>$6.00</b></div>
            <div><span>Fix flaky test</span><b>$2.00</b></div>
          </div>
        </div>
        <table class="panel table">
          <caption>› Refactor billing export · 3f9c2a1b</caption>
          <thead><tr><th>Agent</th><th>Total</th><th>Main</th><th>Child</th><th>Kids</th></tr></thead>
          <tbody>
            <tr class="selected"><th>› codex</th><td>$12.00</td><td>$8.00</td><td>$4.00</td><td>+2</td></tr>
            <tr><th>claude</th><td>$6.00</td><td>$6.00</td><td>$0.00</td><td>0</td></tr>
            <tr><th>codex</th><td>$2.00</td><td>$2.00</td><td>$0.00</td><td>0</td></tr>
          </tbody>
        </table>
      </fieldset>
      <p>After installing agburn, run</p>
      <pre><code>agburn --watch</code></pre>
    </section>`;
const HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>agburn — Per-session cost &amp; token usage for AI coding agents</title>
  <meta name="description" content="CLI that joins ccusage cost and token data with session titles and activity times across Claude Code, Codex CLI, and Antigravity." />
  <link rel="icon" href="${FAVICON}">
  <style>
    :root {
      color-scheme: dark;
      --bg: #0f0a08; --card: #1b1412; --border: #594039; --text: #f0e5e2;
      --muted: #c8b3ad; --accent: #f89177; --code-bg: #0f0a08; --selected: #36201a;
      --model: #bcc0f8; --bar: #2d304d;
    }
    @media (prefers-color-scheme: light) {
      :root {
        color-scheme: light;
        --bg: #fdf5f2; --card: #fff; --border: #ddc3ba; --text: #231714;
        --muted: #715951; --accent: #8b3722; --code-bg: #fdf5f2; --selected: #ffe7df;
        --model: #1c2058; --bar: #caccee;
      }
    }
    .watch h2 { display: flex; align-items: baseline; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
    .watch small { font-size: 13px; color: var(--accent); font-weight: 500; }
    fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
    legend { position: absolute; clip-path: inset(50%); }
    .views { display: flex; gap: 6px; }
    .views label {
      position: relative; flex: 1; text-align: center; cursor: pointer;
      padding: 10px 0; border-radius: 6px; font-size: 14px; font-weight: 600;
      border: 1px solid var(--border);
    }
    .views input { position: absolute; inset: 0; margin: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; }
    .views label:has(:checked) { background: var(--accent); color: var(--bg); border-color: var(--accent); }
    .views label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
    .panel {
      display: none; margin-top: 16px; gap: 18px; grid-template-columns: 1.15fr 1fr;
      font: 14px/1.55 ui-monospace, Menlo, Consolas, monospace;
    }
    fieldset:has([value="Explorer"]:checked) .explorer,
    fieldset:has([value="Dashboard"]:checked) .dashboard { display: grid; }
    fieldset:has([value="Table"]:checked) .table { display: table; }
    .panel h3 { margin: 0 0 6px; color: var(--muted); font-size: 13px; }
    .panel h3:not(:first-child) { margin-top: 18px; }
    .panel > div > div { display: flex; justify-content: space-between; gap: 6px; padding: 5px 8px; }
    .panel span:last-child { white-space: nowrap; }
    .selected { background: var(--selected); color: var(--accent); }
    .inspector { border-left: 1px solid var(--border); padding-left: 18px; }
    .cost { color: var(--model); background: var(--bar); padding: 0 4px; }
    .half { background: linear-gradient(to right, var(--bar) 50%, transparent 50%); }
    .tokens { font-size: 12px; color: var(--muted); }
    .table { width: 100%; border-collapse: collapse; text-align: right; }
    caption { text-align: left; padding: 6px 0 14px; color: var(--accent); }
    .table th, .table td { padding: 6px 2px; }
    .table th:first-child { text-align: left; }
    .watch p { margin: 20px 0 0; font-size: 14px; }
    .watch a { color: var(--accent); }
    .watch pre { white-space: pre-wrap; overflow-wrap: anywhere; }
    @media (max-width: 760px) {
      .panel { grid-template-columns: 1fr; }
      .inspector { border-left: 0; padding-left: 0; padding-top: 16px; border-top: 1px solid var(--border); }
    }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.6; }
    main { max-width: 880px; margin: 0 auto; padding: 36px 24px 80px; }
    header { margin-bottom: 36px; }
    .icon { width: 48px; height: 48px; }
    h1 { font-size: 40px; line-height: 1.15; margin: 0 0 12px; letter-spacing: -0.02em; }
    .lead { font-size: 18px; color: var(--muted); margin: 0; }
    .links { display: flex; gap: 12px; flex-wrap: wrap; margin-top: 22px; }
    .btn { display: inline-block; padding: 9px 16px; border-radius: 8px; font-size: 14px; font-weight: 600; text-decoration: none; border: 1px solid var(--border); color: var(--text); background: var(--card); }
    .btn.primary { background: var(--accent); border-color: var(--accent); color: var(--bg); }
    section { margin-top: 24px; padding: 22px; background: var(--card); border: 1px solid var(--border); border-radius: 12px; }
    h2 { font-size: 17px; margin: 0 0 12px; }
    pre { margin: 10px 0 0; padding: 12px 14px; background: var(--code-bg); border: 1px solid var(--border); border-radius: 8px; overflow-x: auto; font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 13px; color: var(--text); }
    .label { font-size: 13px; color: var(--muted); margin-top: 14px; }
    .label:first-of-type { margin-top: 0; }
    ul { margin: 8px 0 0; padding-left: 20px; color: var(--muted); }
    li strong { color: var(--text); }
    footer { margin-top: 40px; font-size: 13px; color: var(--muted); }
    footer a { color: var(--muted); }
    @media (max-width: 480px) {
      main { padding: 24px 12px 48px; }
      section { padding: 14px; }
      .panel, .views label { font-size: 12px; }
      .panel > div > div { padding: 5px 2px; }
    }
  </style>
</head>
<body>
  <main>
    <header>
      ${ICON}
      <h1>agburn</h1>
      <p class="lead">Per-session cost and token usage across your local AI coding agents.</p>
      <div class="links">
        <a class="btn primary" href="https://github.com/edudar-dev/agburn">GitHub Repository</a>
        <a class="btn" href="https://github.com/edudar-dev/agburn/releases">Releases</a>
        <a class="btn" href="/install.sh">install.sh</a>
        <a class="btn" href="/install.ps1">install.ps1</a>
      </div>
    </header>
    ${PREVIEW}
    <section>
      <h2>Install a published release</h2>
      <div class="label">macOS / Linux</div>
      <pre><code>curl -fsSL https://agburn.edudar.dev/install.sh | sh</code></pre>
      <div class="label">Windows (PowerShell)</div>
      <pre><code>irm https://agburn.edudar.dev/install.ps1 | iex</code></pre>
      <div class="label">Homebrew</div>
      <pre><code>brew install edudar-dev/agburn/agburn</code></pre>
      <div class="label">npm / Bun</div>
      <pre><code>npm install -g @edudar.dev/agburn</code></pre>
      <div class="label">pip / uv</div>
      <pre><code>pip install agburn</code></pre>
    </section>
    <section>
      <h2>Supported Agents</h2>
      <ul>
        <li><strong>Claude Code</strong></li>
        <li><strong>Codex CLI</strong></li>
        <li><strong>Antigravity</strong> (IDE and CLI)</li>
      </ul>
    </section>
    <footer>
      MIT Licensed &middot; <a href="https://github.com/edudar-dev/agburn">edudar-dev/agburn</a>
    </footer>
  </main>
</body>
</html>`;

export default {
  /**
   * Serves the landing page and the installers of the latest GitHub release; any other
   * path is 404.
   * @param {Request} request
   * @returns {Promise<Response>}
   */
  async fetch(request) {
    const { pathname } = new URL(request.url);
    if (PAGE_PATHS.has(pathname)) {
      return new Response(HTML, { headers: { "content-type": "text/html; charset=utf-8", ...CACHED } });
    }
    if (INSTALLER_PATHS.has(pathname)) return serveInstaller(pathname.slice(1));
    return textResponse(404, "Not Found\n", UNCACHED);
  }
};

async function serveInstaller(file) {
  const tag = await latestTag(file);
  // Following GitHub's own redirect cannot go stale, unlike a tag pinned in this file.
  const script = await releaseAsset(tag ? `download/${tag}/${file}` : `latest/download/${file}`);
  const release = tag ? { "x-agburn-release": tag } : {};
  if (script !== null) return textResponse(200, script, { ...CACHED, ...release });
  // An error status makes `curl -f` stop, so nothing is piped into a shell.
  return textResponse(502, "The installer could not be fetched from GitHub.\n", { ...UNCACHED, ...release });
}

// GitHub redirects a "latest" download to a URL that names the tag. Unlike asking the
// REST API, this does not count against its hourly limit for anonymous requests, which
// Workers share with everyone else on the same outgoing address.
async function latestTag(file) {
  const url = `${RELEASES}/latest/download/${file}`;
  try {
    const response = await fetch(url, { ...EDGE_CACHE, redirect: "manual" });
    const location = response.headers.get("location") ?? "";
    const tag = location.startsWith(RELEASES) && location.slice(RELEASES.length).match(TAGGED_DOWNLOAD)?.[1];
    if (tag) return tag;
    console.error(`No release tag from ${url}: HTTP ${response.status}`);
  } catch (error) {
    console.error(`Cannot reach ${url}: ${error}`);
  }
  return null;
}

async function releaseAsset(path) {
  const url = `${RELEASES}/${path}`;
  try {
    const response = await fetch(url, EDGE_CACHE);
    if (response.ok) return await response.text();
    console.error(`Cannot fetch ${url}: HTTP ${response.status}`);
  } catch (error) {
    console.error(`Cannot reach ${url}: ${error}`);
  }
  return null;
}

function textResponse(status, body, headers) {
  return new Response(body, { status, headers: { "content-type": "text/plain; charset=utf-8", ...headers } });
}
