// The landing page's own copy, laid out by the shared edition.
import { edition } from "./edition.js";
import { flameStyles } from "./flames.js";
import { howItWorks, howStyles, wholeBill } from "./how.js";
import { FAVICON, ICON } from "./icon.js";
import { watch, watchStyles } from "./watch.js";

const REPOSITORY = "https://github.com/edudar-dev/agburn";
// The hue of the terminal palette in src/interactive/style.rs.
const HUE = 35;

const LINKS = `
<a href="${REPOSITORY}#readme" aria-label="Docs" title="Docs">
<svg class="mobile-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M12 6C9 4 5 4 2 5v14c3-1 7-1 10 1 3-2 7-2 10-1V5c-3-1-7-1-10 1v14"/></svg><span>Docs</span></a>
<a href="${REPOSITORY}/releases" aria-label="Releases" title="Releases">
<svg class="mobile-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M3 3h9l9 9a2 2 0 0 1 0 2.8L14.8 21a2 2 0 0 1-2.8 0l-9-9z M8 7a1 1 0 1 0 0 2 1 1 0 1 0 0-2"/></svg><span>Releases</span></a>
<a href="${REPOSITORY}" aria-label="GitHub" title="GitHub">
<svg width="19" height="19" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
<path d="M12 0a12 12 0 0 0-3.8 23.4c.6.1.8-.3.8-.6v-2.3c-3.34.72-4.04-1.42-4.04-1.42-.55-1.39-1.34-1.76-1.34-1.76-1.09-.74.08-.73.08-.73 1.21.08 1.84 1.24 1.84 1.24 1.07 1.83 2.81 1.3 3.5.99.1-.78.41-1.31.76-1.61-2.67-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.12-.3-.54-1.52.12-3.18 0 0 1.01-.32 3.3 1.23a11.5 11.5 0 0 1 6.01 0c2.29-1.55 3.3-1.23 3.3-1.23.66 1.66.24 2.88.12 3.18a4.63 4.63 0 0 1 1.24 3.22c0 4.61-2.81 5.62-5.48 5.92.43.37.81 1.1.81 2.22v3.38c0 .32.22.71.83.59A12 12 0 0 0 12 0Z"/>
</svg><span>GitHub</span></a>`;

const INSTALL = `<section id="install">
<h2>Install</h2>
<div class="methods" role="group" aria-label="Installation method">
<input type="radio" name="method" id="scripts" checked><label for="scripts">Scripts</label>
<div>
<h3>macOS and Linux</h3>
<pre><code>curl -fsSL https://agburn.edudar.dev/install.sh | sh</code></pre>
<h3>Windows (PowerShell)</h3>
<pre><code>irm https://agburn.edudar.dev/install.ps1 | iex</code></pre>
<details>
<summary>Install locations and verification</summary>
<p>The installers check the download against the release’s <code>SHA256SUMS.txt</code>.
<code>install.sh</code> installs to <code>~/.local/bin</code> and says so if that is not on your
<code>PATH</code>; <code>install.ps1</code> installs to <code>%LOCALAPPDATA%\\agburn\\bin</code> and adds it to
your user <code>PATH</code>. Set <code>AGBURN_INSTALL_DIR</code> to install elsewhere, or
<code>AGBURN_VERSION</code> to pick a release.</p>
</details>
</div>
<input type="radio" name="method" id="homebrew"><label for="homebrew">Homebrew</label>
<div>
<h3>Homebrew (macOS and Linux)</h3>
<pre><code>brew install edudar-dev/agburn/agburn</code></pre>
<p>The formula comes from agburn’s own tap, so Homebrew may ask you to confirm that it should trust it.</p>
</div>
<input type="radio" name="method" id="npm"><label for="npm">npm</label>
<div>
<h3>npm or Bun (all supported targets)</h3>
<pre><code>npm install -g @edudar.dev/agburn</code></pre>
<pre><code>bun add -g @edudar.dev/agburn</code></pre>
<p>The npm launcher needs Node.js 18 or newer.</p>
</div>
<input type="radio" name="method" id="pypi"><label for="pypi">uv / pip</label>
<div>
<h3>PyPI (all supported targets)</h3>
<pre><code>uv tool install agburn</code></pre>
<pre><code>pip install agburn</code></pre>
</div>
<input type="radio" name="method" id="archive"><label for="archive">Archive</label>
<div>
<h3>Release archive</h3>
<p>Download the archive for your platform and <code>SHA256SUMS.txt</code> from the
<a href="${REPOSITORY}/releases/latest">latest release</a> into one folder and run the check below there.
Unpack it and keep <code>agburn</code> and <code>ccusage</code> together, in a folder on your <code>PATH</code>.</p>
<h3>Check on Linux (GNU coreutils)</h3>
<pre><code>sha256sum --ignore-missing -c SHA256SUMS.txt</code></pre>
<h3>Check on macOS</h3>
<pre><code>shasum -a 256 --ignore-missing -c SHA256SUMS.txt</code></pre>
<h3>Check on Windows</h3>
<p>Compare this hash with the archive’s line in <code>SHA256SUMS.txt</code>.</p>
<pre><code>Get-FileHash agburn-*-windows-x64.zip</code></pre>
</div>
</div>
</section>`;

const QUICK_START = `<section id="quick-start">
<h2>Quick start</h2>
<p>There is nothing to set up. List your 15 most recent sessions, across all agents:</p>
<pre><code>agburn</code></pre>
<p>Or leave it open while you work. It refreshes every minute:</p>
<pre><code>agburn --watch</code></pre>
<p><kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> switch views, <kbd>↑</kbd> <kbd>↓</kbd> pick a session, <kbd>→</kbd>
opens its subagents and <kbd>q</kbd> quits.</p>
<details>
<summary>Follow only what starts now</summary>
<p>Show sessions active since launch, refreshed every 30 seconds.</p>
<pre><code>agburn --now --watch -i 30</code></pre>
</details>
<p>Run <code>agburn --help</code> for all options.</p>
</section>`;

const PLATFORMS = `<section>
<h2>Supported targets</h2>
<ul>
<li>macOS 14 or later · Apple silicon and Intel</li>
<li>Linux with glibc 2.39 or later · x64 and ARM64</li>
<li>Windows · x64</li>
</ul>
<p>Each package bundles its own pinned <code>ccusage</code>.</p>
</section>
<section id="privacy">
<h2>Privacy</h2>
<p><b>Local</b> agburn reads your agents’ files on this machine and sends nothing anywhere. The README lists
<a href="${REPOSITORY}#data-sources--privacy">every folder it reads</a>.</p>
<p><b>ccusage</b> Runs with <code>DO_NOT_TRACK=1</code>. It may still fetch model prices from the network.</p>
<p><b>Sharing</b> Reports include chat titles and the start of your first prompt. Review them before you share one.</p>
</section>`;

const STYLES = `
.row > section:only-of-type { grid-column: 1 / -1; padding-right: 0; }
.headline { margin: 1.4rem 0 1.8rem; font: bold clamp(32px, 4.9vw, 65px)/1.02 var(--serif); letter-spacing: -.05em; }
.headline em { font-weight: 400; color: var(--link); }
.methods + * { margin-top: 1rem; }
@media (max-width: 39rem) { .methods { column-gap: .1rem; } .methods label { font-size: .84rem; padding: .42rem .42rem; } }
kbd { font: .84em var(--mono); padding: .08em .42em; border: 1px solid var(--border); border-bottom-width: 2px; border-radius: .25rem; background: var(--surface); }
#platforms h2 { font-size: 1.55rem; }
#platforms p, #platforms li { font-size: .93rem; }
#platforms ul + p { margin-top: .9rem; }
#platforms b { margin-right: .5rem; }
`;

/** Render the landing page with the latest validated release tag, when available. */
export const landingPage = (tag) =>
  edition({
    name: "agburn", hue: HUE, icon: ICON, favicon: FAVICON,
    tagline: "what every coding-agent session cost",
    description: "A CLI that shows the cost and tokens of every Claude Code, Codex and Antigravity session, with its subagents folded in.",
    banner: `<h2 class="headline">See what every session <em>burned.</em></h2>`,
    styles: flameStyles + howStyles + watchStyles + STYLES,
    links: LINKS,
    index: [["how", "How it works"], ["watch", "Watch"], ["install", "Install"], ["quick-start", "Quick start"], ["platforms", "Platforms"]],
    version: tag ? `<a class="version" href="${REPOSITORY}/releases/tag/${tag}">${tag}</a>` : "",
    rows: [
      { content: `${howItWorks}\n${wholeBill}` },
      { content: watch },
      { content: `${INSTALL}\n${QUICK_START}` },
      { id: "platforms", content: PLATFORMS },
    ],
    footer: `MIT license. <a href="${REPOSITORY}">edudar-dev/agburn</a>`,
  });
