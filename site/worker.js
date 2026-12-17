const REPO = "edudar-dev/agburn";
const HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>agburn — Per-session cost &amp; token usage for AI coding agents</title>
  <meta name="description" content="CLI that joins ccusage cost and token data with session titles and activity times across Claude Code, Codex, OpenCode, Gemini CLI, and Antigravity." />
  <style>
    :root { color-scheme: dark; --bg: #0b0d10; --card: #13171d; --border: #232a35; --text: #e6edf3; --muted: #8b949e; --accent: #f97316; --code-bg: #0d1117; }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.6; }
    main { max-width: 780px; margin: 0 auto; padding: 56px 24px 80px; }
    header { margin-bottom: 36px; }
    .badge { display: inline-block; font-size: 12px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--accent); background: rgba(249, 115, 22, 0.12); border: 1px solid rgba(249, 115, 22, 0.3); border-radius: 999px; padding: 3px 10px; margin-bottom: 14px; }
    h1 { font-size: 40px; line-height: 1.15; margin: 0 0 12px; letter-spacing: -0.02em; }
    .lead { font-size: 18px; color: var(--muted); margin: 0; }
    .links { display: flex; gap: 12px; flex-wrap: wrap; margin-top: 22px; }
    .btn { display: inline-block; padding: 9px 16px; border-radius: 8px; font-size: 14px; font-weight: 600; text-decoration: none; border: 1px solid var(--border); color: var(--text); background: var(--card); }
    .btn.primary { background: var(--accent); border-color: var(--accent); color: #0b0d10; }
    section { margin-top: 32px; padding: 22px; background: var(--card); border: 1px solid var(--border); border-radius: 12px; }
    h2 { font-size: 17px; margin: 0 0 12px; }
    pre { margin: 10px 0 0; padding: 12px 14px; background: var(--code-bg); border: 1px solid var(--border); border-radius: 8px; overflow-x: auto; font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 13px; color: #c9d1d9; }
    .label { font-size: 13px; color: var(--muted); margin-top: 14px; }
    .label:first-of-type { margin-top: 0; }
    ul { margin: 8px 0 0; padding-left: 20px; color: var(--muted); }
    li strong { color: var(--text); }
    footer { margin-top: 40px; font-size: 13px; color: var(--muted); }
    footer a { color: var(--muted); }
  </style>
</head>
<body>
  <main>
    <header>
      <span class="badge">CLI Tool</span>
      <h1>agburn</h1>
      <p class="lead">Per-session cost and token usage across your local AI coding agents.</p>
      <div class="links">
        <a class="btn primary" href="https://github.com/edudar-dev/agburn">GitHub Repository</a>
        <a class="btn" href="https://github.com/edudar-dev/agburn/releases">Releases</a>
        <a class="btn" href="/install.sh">install.sh</a>
        <a class="btn" href="/install.ps1">install.ps1</a>
      </div>
    </header>
    <section>
      <h2>Install</h2>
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
        <li><strong>Codex</strong></li>
        <li><strong>OpenCode</strong></li>
        <li><strong>Gemini CLI</strong></li>
        <li><strong>Antigravity</strong></li>
      </ul>
    </section>
    <footer>
      MIT Licensed &middot; <a href="https://github.com/edudar-dev/agburn">edudar-dev/agburn</a>
    </footer>
  </main>
</body>
</html>`;

// Returns null when the lookup fails; the reason is logged.
async function resolveLatestTag() {
  try {
    const res = await fetch("https://api.github.com/repos/" + REPO + "/releases/latest", {
      headers: { "User-Agent": "agburn-site-worker", "Accept": "application/vnd.github+json" },
      cf: { cacheTtl: 300, cacheEverything: true }
    });
    if (!res.ok) {
      console.error("Latest release lookup returned HTTP " + res.status);
      return null;
    }
    const data = await res.json();
    if (data && typeof data.tag_name === "string" && data.tag_name.length > 0) {
      return data.tag_name;
    }
    console.error("Latest release lookup returned no tag_name");
  } catch (error) {
    console.error("Latest release lookup failed: " + error);
  }
  return null;
}

async function serveInstaller(filename) {
  const tag = await resolveLatestTag();
  // GitHub's `latest` redirect needs no API call, so it still works when the lookup is
  // rate limited, and it cannot go stale.
  const releasePath = tag ? "download/" + tag : "latest/download";
  const releaseUrl = "https://github.com/" + REPO + "/releases/" + releasePath + "/" + filename;
  let upstream = await fetch(releaseUrl, {
    headers: { "User-Agent": "agburn-site-worker" },
    cf: { cacheTtl: 300, cacheEverything: true }
  });
  if (!upstream.ok && tag) {
    const rawUrl = "https://raw.githubusercontent.com/" + REPO + "/" + tag + "/packaging/install/" + filename;
    upstream = await fetch(rawUrl, {
      headers: { "User-Agent": "agburn-site-worker" },
      cf: { cacheTtl: 300, cacheEverything: true }
    });
  }
  if (!upstream.ok) {
    return new Response("Failed to fetch " + filename + " (" + upstream.status + ")", {
      status: 502,
      headers: { "content-type": "text/plain; charset=utf-8" }
    });
  }
  const body = await upstream.text();
  const headers = {
    "content-type": "text/plain; charset=utf-8",
    "cache-control": "public, max-age=300"
  };
  if (tag) {
    headers["x-agburn-release"] = tag;
  }
  return new Response(body, { status: 200, headers });
}

export default {
  async fetch(request) {
    const url = new URL(request.url);
    if (url.pathname === "/" || url.pathname === "/index.html") {
      return new Response(HTML, {
        status: 200,
        headers: {
          "content-type": "text/html; charset=utf-8",
          "cache-control": "public, max-age=300"
        }
      });
    }
    if (url.pathname === "/install.sh") {
      return serveInstaller("install.sh");
    }
    if (url.pathname === "/install.ps1") {
      return serveInstaller("install.ps1");
    }
    return new Response("Not Found", { status: 404 });
  }
};