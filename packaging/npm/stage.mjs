#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, "..", "..");

const TARGET_MAP = {
  "macos-arm64": { pkgDir: "darwin-arm64", exeExt: "" },
  "darwin-arm64": { pkgDir: "darwin-arm64", exeExt: "" },
  "macos-x64": { pkgDir: "darwin-x64", exeExt: "" },
  "darwin-x64": { pkgDir: "darwin-x64", exeExt: "" },
  "linux-x64": { pkgDir: "linux-x64", exeExt: "" },
  "linux-arm64": { pkgDir: "linux-arm64", exeExt: "" },
  "windows-x64": { pkgDir: "win32-x64", exeExt: ".exe" },
  "win32-x64": { pkgDir: "win32-x64", exeExt: ".exe" },
};

const DOC_FILES = ["LICENSE", "README.md", "THIRD_PARTY_NOTICES.md"];

function parseArgs(argv) {
  const options = {
    distDir: path.join(REPO_ROOT, "dist"),
    outDir: path.join(SCRIPT_DIR, "out"),
    version: null,
    targets: [],
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--dist" && i + 1 < argv.length) {
      options.distDir = path.resolve(argv[++i]);
    } else if (arg === "--out" && i + 1 < argv.length) {
      options.outDir = path.resolve(argv[++i]);
    } else if (arg === "--version" && i + 1 < argv.length) {
      options.version = argv[++i];
    } else if (arg === "--target" && i + 1 < argv.length) {
      options.targets.push(argv[++i]);
    } else {
      throw new Error(`Unknown or incomplete argument: ${arg}`);
    }
  }

  return options;
}

function readCargoVersion() {
  const cargoTomlPath = path.join(REPO_ROOT, "Cargo.toml");
  const content = fs.readFileSync(cargoTomlPath, "utf8");
  const match = content.match(/^version\s*=\s*"([^"]+)"/m);
  if (!match) {
    throw new Error(`Could not find package version in ${cargoTomlPath}`);
  }
  return match[1];
}

function copyFilePreservingMode(src, dest) {
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.copyFileSync(src, dest);
  const { mode } = fs.statSync(src);
  fs.chmodSync(dest, mode);
}

function requireFile(filePath) {
  if (!fs.existsSync(filePath) || !fs.statSync(filePath).isFile()) {
    throw new Error(`Missing required file: ${filePath}`);
  }
}

function resolveTargets(distDir, explicitTargets) {
  if (explicitTargets.length > 0) {
    return explicitTargets;
  }
  if (!fs.existsSync(distDir)) {
    throw new Error(`Distribution directory does not exist: ${distDir}`);
  }
  const entries = fs.readdirSync(distDir, { withFileTypes: true });
  const discovered = entries
    .filter((entry) => entry.isDirectory() && Object.hasOwn(TARGET_MAP, entry.name))
    .map((entry) => entry.name)
    .sort();
  if (discovered.length === 0) {
    throw new Error(`No supported target directories found under ${distDir}`);
  }
  return discovered;
}

function stagePlatformPackage(targetName, distDir, outDir, version) {
  const mapping = TARGET_MAP[targetName];
  if (!mapping) {
    throw new Error(`Unsupported target "${targetName}"`);
  }

  const targetDistDir = path.join(distDir, targetName);
  if (!fs.existsSync(targetDistDir)) {
    throw new Error(`Missing target dist directory: ${targetDistDir}`);
  }

  const pkgOutDir = path.join(outDir, mapping.pkgDir);
  fs.rmSync(pkgOutDir, { recursive: true, force: true });
  fs.mkdirSync(path.join(pkgOutDir, "bin"), { recursive: true });

  const binaries = [`agburn${mapping.exeExt}`, `ccusage${mapping.exeExt}`];
  for (const binaryName of binaries) {
    const src = path.join(targetDistDir, binaryName);
    requireFile(src);
    copyFilePreservingMode(src, path.join(pkgOutDir, "bin", binaryName));
  }

  for (const docFile of DOC_FILES) {
    const src = path.join(targetDistDir, docFile);
    requireFile(src);
    copyFilePreservingMode(src, path.join(pkgOutDir, docFile));
  }

  const manifestSrc = path.join(
    SCRIPT_DIR,
    "platforms",
    mapping.pkgDir,
    "package.json"
  );
  const manifest = JSON.parse(fs.readFileSync(manifestSrc, "utf8"));
  manifest.version = version;
  fs.writeFileSync(
    path.join(pkgOutDir, "package.json"),
    `${JSON.stringify(manifest, null, 2)}\n`
  );

  return mapping.pkgDir;
}

function stageCommandPackage(outDir, version) {
  const cmdSrcDir = path.join(SCRIPT_DIR, "agburn");
  const cmdOutDir = path.join(outDir, "agburn");
  fs.rmSync(cmdOutDir, { recursive: true, force: true });

  const binSrc = path.join(cmdSrcDir, "bin", "agburn.js");
  requireFile(binSrc);
  copyFilePreservingMode(binSrc, path.join(cmdOutDir, "bin", "agburn.js"));

  const manifestSrc = path.join(cmdSrcDir, "package.json");
  const manifest = JSON.parse(fs.readFileSync(manifestSrc, "utf8"));
  manifest.version = version;
  if (manifest.optionalDependencies) {
    for (const dep of Object.keys(manifest.optionalDependencies)) {
      manifest.optionalDependencies[dep] = version;
    }
  }
  fs.writeFileSync(
    path.join(cmdOutDir, "package.json"),
    `${JSON.stringify(manifest, null, 2)}\n`
  );
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const version = options.version ?? readCargoVersion();
  if (!version) {
    throw new Error("Resolved package version is empty");
  }

  const targets = resolveTargets(options.distDir, options.targets);
  fs.mkdirSync(options.outDir, { recursive: true });

  const stagedPlatforms = targets.map((target) =>
    stagePlatformPackage(target, options.distDir, options.outDir, version)
  );
  stageCommandPackage(options.outDir, version);

  console.log(
    `Staged agburn@${version} and platform packages [${stagedPlatforms.join(", ")}] into ${options.outDir}`
  );
}

try {
  main();
} catch (error) {
  console.error(`stage.mjs: ${error.message}`);
  process.exit(1);
}
