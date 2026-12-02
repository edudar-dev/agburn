#!/usr/bin/env node

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, "..", "..");

const HOST_TARGETS = {
  "darwin:arm64": { distTarget: "macos-arm64", pkgDir: "darwin-arm64", exeExt: "" },
  "darwin:x64": { distTarget: "macos-x64", pkgDir: "darwin-x64", exeExt: "" },
  "linux:x64": { distTarget: "linux-x64", pkgDir: "linux-x64", exeExt: "" },
  "linux:arm64": { distTarget: "linux-arm64", pkgDir: "linux-arm64", exeExt: "" },
  "win32:x64": { distTarget: "windows-x64", pkgDir: "win32-x64", exeExt: ".exe" },
};

const DOC_FILES = ["LICENSE", "README.md", "THIRD_PARTY_NOTICES.md"];

function parseBinaryArg(argv, exeExt) {
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--binary" && i + 1 < argv.length) {
      return path.resolve(argv[i + 1]);
    }
  }
  return path.join(REPO_ROOT, "target", "debug", `agburn${exeExt}`);
}

function copyDirRecursive(srcDir, destDir) {
  fs.mkdirSync(destDir, { recursive: true });
  for (const entry of fs.readdirSync(srcDir, { withFileTypes: true })) {
    const srcPath = path.join(srcDir, entry.name);
    const destPath = path.join(destDir, entry.name);
    if (entry.isDirectory()) {
      copyDirRecursive(srcPath, destPath);
    } else {
      fs.copyFileSync(srcPath, destPath);
      const { mode } = fs.statSync(srcPath);
      fs.chmodSync(destPath, mode);
    }
  }
}

function runNode(args, cwd) {
  return spawnSync(process.execPath, args, {
    cwd,
    encoding: "utf8",
  });
}

function main() {
  const hostKey = `${process.platform}:${process.arch}`;
  const host = HOST_TARGETS[hostKey];
  if (!host) {
    throw new Error(`Unsupported host platform/arch: ${hostKey}`);
  }

  const agburnBin = parseBinaryArg(process.argv.slice(2), host.exeExt);
  if (!fs.existsSync(agburnBin)) {
    throw new Error(
      `Missing agburn binary at ${agburnBin}. Run "cargo build --offline --locked" first.`
    );
  }

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "agburn-npm smoke 🧪-"));
  try {
    const distTargetDir = path.join(tempRoot, "dist", host.distTarget);
    const outDir = path.join(tempRoot, "out");
    fs.mkdirSync(distTargetDir, { recursive: true });

    const stagedAgburn = path.join(distTargetDir, `agburn${host.exeExt}`);
    fs.copyFileSync(agburnBin, stagedAgburn);
    fs.chmodSync(stagedAgburn, 0o755);

    const syntheticCcusage = path.join(distTargetDir, `ccusage${host.exeExt}`);
    fs.writeFileSync(syntheticCcusage, "#!/bin/sh\necho ccusage-synthetic\n");
    fs.chmodSync(syntheticCcusage, 0o755);

    for (const docFile of DOC_FILES) {
      fs.copyFileSync(
        path.join(REPO_ROOT, docFile),
        path.join(distTargetDir, docFile)
      );
    }

    const stageResult = runNode(
      [
        path.join(SCRIPT_DIR, "stage.mjs"),
        "--dist",
        path.join(tempRoot, "dist"),
        "--out",
        outDir,
        "--version",
        "0.1.0-smoke",
      ],
      REPO_ROOT
    );
    assert.equal(
      stageResult.status,
      0,
      `stage.mjs failed:\nstdout: ${stageResult.stdout}\nstderr: ${stageResult.stderr}`
    );

    const cmdManifest = JSON.parse(
      fs.readFileSync(path.join(outDir, "agburn", "package.json"), "utf8")
    );
    assert.equal(cmdManifest.version, "0.1.0-smoke");
    assert.equal(cmdManifest.scripts, undefined);
    for (const depVersion of Object.values(cmdManifest.optionalDependencies)) {
      assert.equal(depVersion, "0.1.0-smoke");
    }

    const platformManifest = JSON.parse(
      fs.readFileSync(path.join(outDir, host.pkgDir, "package.json"), "utf8")
    );
    assert.equal(platformManifest.version, "0.1.0-smoke");
    assert.equal(platformManifest.scripts, undefined);

    const nodeModulesDir = path.join(tempRoot, "install", "node_modules");
    copyDirRecursive(
      path.join(outDir, "agburn"),
      path.join(nodeModulesDir, "@edudar.dev", "agburn")
    );
    copyDirRecursive(
      path.join(outDir, host.pkgDir),
      path.join(nodeModulesDir, "@edudar.dev", `agburn-${host.pkgDir}`)
    );

    const wrapperPath = path.join(
      nodeModulesDir,
      "@edudar.dev",
      "agburn",
      "bin",
      "agburn.js"
    );

    const versionRun = runNode([wrapperPath, "--version"], tempRoot);
    assert.equal(
      versionRun.status,
      0,
      `--version failed (status ${versionRun.status}): ${versionRun.stderr}`
    );
    assert.match(versionRun.stdout, /agburn/i);

    const helpRun = runNode([wrapperPath, "--help"], tempRoot);
    assert.equal(
      helpRun.status,
      0,
      `--help failed (status ${helpRun.status}): ${helpRun.stderr}`
    );
    assert.match(helpRun.stdout, /agburn/i);

    console.log("npm packaging smoke test passed");
  } finally {
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

main();
