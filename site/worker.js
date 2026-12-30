import { landingPage } from "./page.js";

const RELEASES = "https://github.com/edudar-dev/agburn/releases";
const CACHE_SECONDS = 300;
const CACHED = { "cache-control": `public, max-age=${CACHE_SECONDS}` };
const UNCACHED = { "cache-control": "no-store" };
// A negative lifetime keeps GitHub's errors out of the cache, so they end when GitHub recovers.
const EDGE_CACHE = {
  cf: { cacheEverything: true, cacheTtlByStatus: { "200-399": CACHE_SECONDS, "400-599": -1 } }
};
const TAGGED_DOWNLOAD = /^\/download\/(v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\//;
const PAGE_PATHS = new Set(["/", "/index.html"]);
const INSTALLER_PATHS = new Set(["/install.sh", "/install.ps1"]);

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
      // The page leaves out the version when GitHub names no tag.
      const page = landingPage(await latestTag("install.sh"));
      return new Response(page, { headers: { "content-type": "text/html; charset=utf-8", ...CACHED } });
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
