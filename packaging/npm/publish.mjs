#!/usr/bin/env node

import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const STAGE_SCRIPT = path.join(SCRIPT_DIR, "stage.mjs");

const PLATFORM_PUBLISH_ORDER = [
  "darwin-arm64",
  "darwin-x64",
  "linux-x64",
  "linux-arm64",
  "win32-x64",
];

const ARCHIVE_TARGETS = [
  { target: "macos-arm64", ext: "tar.gz" },
  { target: "macos-x64", ext: "tar.gz" },
  { target: "linux-x64", ext: "tar.gz" },
  { target: "linux-arm64", ext: "tar.gz" },
  { target: "windows-x64", ext: "zip" },
];

function usage() {
  console.log(`Publish staged or release-backed @edudar.dev/agburn npm packages.

Usage:
  node packaging/npm/publish.mjs --from-release <tag> [options]
  node packaging/npm/publish.mjs --staged <dir> [options]

Options:
  --from-release <tag>  Download GitHub release <tag> assets, verify SHA256SUMS.txt,
                        extract, stage, and publish.
  --staged <dir>        Publish already-staged packages from <dir>
                        (default when --from-release is omitted: packaging/npm/out).
  --tag <dist-tag>      npm dist-tag (e.g. latest, next).
  --otp <code>          One-time password for npm 2FA.
  --dry-run             Pass --dry-run to npm publish.
  -h, --help            Show this help message.`);
}

function parseArgs(argv) {
  const options = {
    fromRelease: null,
    stagedDir: null,
    distTag: null,
    otp: null,
    dryRun: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "-h" || arg === "--help") {
      usage();
      process.exit(0);
    } else if (arg === "--from-release" && i + 1 < argv.length) {
      options.fromRelease = argv[++i];
    } else if (arg === "--staged" && i + 1 < argv.length) {
      options.stagedDir = path.resolve(argv[++i]);
    } else if (arg === "--tag" && i + 1 < argv.length) {
      options.distTag = argv[++i];
    } else if (arg === "--otp" && i + 1 < argv.length) {
      options.otp = argv[++i];
    } else if (arg === "--dry-run") {
      options.dryRun = true;
    } else {
      throw new Error(`Unknown or incomplete argument: ${arg}`);
    }
  }

  if (options.fromRelease && options.stagedDir) {
    throw new Error("Pass either --from-release or --staged, not both");
  }
  if (!options.fromRelease && !options.stagedDir) {
    options.stagedDir = path.join(SCRIPT_DIR, "out");
  }

  return options;
}

function runChecked(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) {
    throw new Error(`Failed to run ${command}: ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(" ")} exited with status ${result.status}`);
  }
}

function verifyChecksums(downloadsDir) {
  const sumsPath = path.join(downloadsDir, "SHA256SUMS.txt");
  const lines = fs
    .readFileSync(sumsPath, "utf8")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);

  const expected = new Map();
  for (const line of lines) {
    const match = line.match(/^([0-9a-fA-F]{64})\s+\*?(.+)$/);
    if (!match) {
      throw new Error(`Malformed SHA256SUMS.txt line: ${line}`);
    }
    expected.set(match[2], match[1].toLowerCase());
  }

  for (const [filename, expectedHash] of expected.entries()) {
    const filePath = path.join(downloadsDir, filename);
    if (!fs.existsSync(filePath)) {
      throw new Error(`Missing release archive listed in SHA256SUMS.txt: ${filename}`);
    }
    const actualHash = crypto
      .createHash("sha256")
      .update(fs.readFileSync(filePath))
      .digest("hex");
    if (actualHash !== expectedHash) {
      throw new Error(
        `Checksum mismatch for ${filename}: expected ${expectedHash}, got ${actualHash}`
      );
    }
  }
}

function extractArchive(archivePath, destDir, ext) {
  fs.mkdirSync(destDir, { recursive: true });
  if (ext === "tar.gz") {
    runChecked("tar", ["-xzf", archivePath, "-C", destDir]);
    return;
  }
  if (process.platform === "win32") {
    runChecked("powershell", [
      "-NoProfile",
      "-Command",
      `Expand-Archive -LiteralPath '${archivePath.replace(/'/g, "''")}' -DestinationPath '${destDir.replace(/'/g, "''")}' -Force`,
    ]);
  } else {
    runChecked("unzip", ["-q", "-o", archivePath, "-d", destDir]);
  }
}

function stageFromRelease(tag, workRoot) {
  const version = tag.replace(/^v/, "");
  const downloadsDir = path.join(workRoot, "downloads");
  const distDir = path.join(workRoot, "dist");
  const stagedDir = path.join(workRoot, "out");
  fs.mkdirSync(downloadsDir, { recursive: true });

  runChecked("gh", ["release", "download", tag, "--dir", downloadsDir, "--clobber"]);
  verifyChecksums(downloadsDir);

  for (const { target, ext } of ARCHIVE_TARGETS) {
    const archivePath = path.join(downloadsDir, `agburn-${version}-${target}.${ext}`);
    extractArchive(archivePath, path.join(distDir, target), ext);
  }

  runChecked(process.execPath, [
    STAGE_SCRIPT,
    "--dist",
    distDir,
    "--out",
    stagedDir,
    "--version",
    version,
  ]);
  return stagedDir;
}

function publishPackage(pkgDir, options) {
  if (!fs.existsSync(path.join(pkgDir, "package.json"))) {
    throw new Error(`Missing staged package.json in ${pkgDir}`);
  }
  const npmCmd = process.platform === "win32" ? "npm.cmd" : "npm";
  const args = ["publish", pkgDir, "--access", "public"];
  if (options.distTag) {
    args.push("--tag", options.distTag);
  }
  if (options.otp) {
    args.push("--otp", options.otp);
  }
  if (options.dryRun) {
    args.push("--dry-run");
  }
  runChecked(npmCmd, args);
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  let tempRoot = null;

  try {
    let stagedDir = options.stagedDir;
    if (options.fromRelease) {
      tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "agburn-npm-publish-"));
      stagedDir = stageFromRelease(options.fromRelease, tempRoot);
    }

    for (const pkg of [...PLATFORM_PUBLISH_ORDER, "agburn"]) {
      publishPackage(path.join(stagedDir, pkg), options);
    }
  } finally {
    if (tempRoot) {
      fs.rmSync(tempRoot, { recursive: true, force: true });
    }
  }
}

try {
  main();
} catch (error) {
  console.error(`publish.mjs: ${error.message}`);
  process.exit(1);
}
