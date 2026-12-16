const REPO = "edudar-dev/agburn";
const FALLBACK_TAG = "v0.1.0";
const HTML = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n  <title>agburn — Per-session cost &amp; token usage for AI coding agents</title>\n  <meta name=\"description\" content=\"CLI that joins ccusage cost and token data with session titles and activity times across Claude Code, Codex, OpenCode, Gemini CLI, and Antigravity.\" />\n  <style>\n    :root { color-scheme: dark; --bg: #0b0d10; --card: #13171d; --border: #232a35; --text: #e6edf3; --muted: #8b949e; --accent: #f97316; --code-bg: #0d1117; }\n    * { box-sizing: border-box; }\n    body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.6; }\n    main { max-width: 780px; margin: 0 auto; padding: 56px 24px 80px; }\n    header { margin-bottom: 36px; }\n    .badge { display: inline-block; font-size: 12px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--accent); background: rgba(249, 115, 22, 0.12); border: 1px solid rgba(249, 115, 22, 0.3); border-radius: 999px; padding: 3px 10px; margin-bottom: 14px; }\n    h1 { font-size: 40px; line-height: 1.15; margin: 0 0 12px; letter-spacing: -0.02em; }\n    .lead { font-size: 18px; color: var(--muted); margin: 0; }\n    .links { display: flex; gap: 12px; flex-wrap: wrap; margin-top: 22px; }\n    .btn { display: inline-block; padding: 9px 16px; border-radius: 8px; font-size: 14px; font-weight: 600; text-decoration: none; border: 1px solid var(--border); color: var(--text); background: var(--card); }\n    .btn.primary { background: var(--accent); border-color: var(--accent); color: #0b0d10; }\n    section { margin-top: 32px; padding: 22px; background: var(--card); border: 1px solid var(--border); border-radius: 12px; }\n    h2 { font-size: 17px; margin: 0 0 12px; }\n    pre { margin: 10px 0 0; padding: 12px 14px; background: var(--code-bg); border: 1px solid var(--border); border-radius: 8px; overflow-x: auto; font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 13px; color: #c9d1d9; }\n    .label { font-size: 13px; color: var(--muted); margin-top: 14px; }\n    .label:first-of-type { margin-top: 0; }\n    ul { margin: 8px 0 0; padding-left: 20px; color: var(--muted); }\n    li strong { color: var(--text); }\n    footer { margin-top: 40px; font-size: 13px; color: var(--muted); }\n    footer a { color: var(--muted); }\n  </style>\n</head>\n<body>\n  <main>\n    <header>\n      <span class=\"badge\">CLI Tool</span>\n      <h1>agburn</h1>\n      <p class=\"lead\">Per-session cost and token usage across your local AI coding agents.</p>\n      <div class=\"links\">\n        <a class=\"btn primary\" href=\"https://github.com/edudar-dev/agburn\">GitHub Repository</a>\n        <a class=\"btn\" href=\"https://github.com/edudar-dev/agburn/releases\">Releases</a>\n        <a class=\"btn\" href=\"/install.sh\">install.sh</a>\n        <a class=\"btn\" href=\"/install.ps1\">install.ps1</a>\n      </div>\n    </header>\n    <section>\n      <h2>Install</h2>\n      <div class=\"label\">macOS / Linux</div>\n      <pre><code>curl -fsSL https://agburn.edudar.dev/install.sh | sh</code></pre>\n      <div class=\"label\">Windows (PowerShell)</div>\n      <pre><code>irm https://agburn.edudar.dev/install.ps1 | iex</code></pre>\n      <div class=\"label\">Homebrew</div>\n      <pre><code>brew install edudar-dev/agburn/agburn</code></pre>\n      <div class=\"label\">npm / Bun</div>\n      <pre><code>npm install -g @edudar.dev/agburn</code></pre>\n      <div class=\"label\">pip / uv</div>\n      <pre><code>pip install agburn</code></pre>\n    </section>\n    <section>\n      <h2>Supported Agents</h2>\n      <ul>\n        <li><strong>Claude Code</strong></li>\n        <li><strong>Codex</strong></li>\n        <li><strong>OpenCode</strong></li>\n        <li><strong>Gemini CLI</strong></li>\n        <li><strong>Antigravity</strong></li>\n      </ul>\n    </section>\n    <footer>\n      MIT Licensed &middot; <a href=\"https://github.com/edudar-dev/agburn\">edudar-dev/agburn</a>\n    </footer>\n  </main>\n</body>\n</html>";

async function resolveLatestTag() {
  try {
    const res = await fetch("https://api.github.com/repos/" + REPO + "/releases/latest", {
      headers: { "User-Agent": "agburn-site-worker", "Accept": "application/vnd.github+json" },
      cf: { cacheTtl: 300, cacheEverything: true }
    });
    if (res.ok) {
      const data = await res.json();
      if (data && typeof data.tag_name === "string" && data.tag_name.length > 0) {
        return data.tag_name;
      }
    }
  } catch {}
  return FALLBACK_TAG;
}

async function serveInstaller(filename) {
  const tag = await resolveLatestTag();
  const releaseUrl = "https://github.com/" + REPO + "/releases/download/" + tag + "/" + filename;
  let upstream = await fetch(releaseUrl, {
    headers: { "User-Agent": "agburn-site-worker" },
    cf: { cacheTtl: 300, cacheEverything: true }
  });
  if (!upstream.ok) {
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
  return new Response(body, {
    status: 200,
    headers: {
      "content-type": "text/plain; charset=utf-8",
      "cache-control": "public, max-age=300",
      "x-agburn-release": tag
    }
  });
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