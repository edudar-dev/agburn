import { FAVICON, ICON } from "./icon.js";
import { watch, watchStyles } from "./watch.js";

const RELEASES = "https://github.com/edudar-dev/agburn/releases";
const CACHE_SECONDS = 300;
const CACHED = { "cache-control": `public, max-age=${CACHE_SECONDS}` };
const UNCACHED = { "cache-control": "no-store" };
const EDGE_CACHE = { cf: { cacheTtl: CACHE_SECONDS, cacheEverything: true } };
const TAGGED_DOWNLOAD = /^\/download\/(v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\//;
const PAGE_PATHS = new Set(["/", "/index.html"]);
const INSTALLER_PATHS = new Set(["/install.sh", "/install.ps1"]);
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
      --muted: #c8b3ad; --accent: #f89177; --code-bg: #0f0a08; --link: var(--accent);
      --hue: 35; --mono: ui-monospace, Menlo, Consolas, monospace;
    }
    @media (prefers-color-scheme: light) {
      :root {
        color-scheme: light;
        --bg: #fdf5f2; --card: #fff; --border: #ddc3ba; --text: #231714;
        --muted: #715951; --accent: #8b3722; --code-bg: #fdf5f2;
      }
    }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.6; }
    main { max-width: 880px; margin: 0 auto; padding: 36px 24px 80px; }
    header { margin-bottom: 36px; }
    .icon { width: 48px; height: 48px; }
    input[type="radio"] { position: absolute; opacity: 0; pointer-events: none; }
    input:focus-visible + label { outline: 2px solid var(--accent); outline-offset: 2px; }
    ${watchStyles}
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
    ${watch}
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
