#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");

const PLATFORM_PACKAGES = {
  "darwin:arm64": { pkg: "@edudar.dev/agburn-darwin-arm64", bin: "bin/agburn" },
  "darwin:x64": { pkg: "@edudar.dev/agburn-darwin-x64", bin: "bin/agburn" },
  "linux:x64": { pkg: "@edudar.dev/agburn-linux-x64", bin: "bin/agburn" },
  "linux:arm64": { pkg: "@edudar.dev/agburn-linux-arm64", bin: "bin/agburn" },
  "win32:x64": { pkg: "@edudar.dev/agburn-win32-x64", bin: "bin/agburn.exe" },
};

const key = `${process.platform}:${process.arch}`;
const target = PLATFORM_PACKAGES[key];
if (!target) {
  console.error(
    `agburn: unsupported platform/architecture (${process.platform}/${process.arch})`
  );
  process.exit(1);
}

let binaryPath;
try {
  binaryPath = require.resolve(`${target.pkg}/${target.bin}`);
} catch (error) {
  console.error(
    `agburn: failed to locate native binary package ${target.pkg} (${error.message})`
  );
  process.exit(1);
}

const result = spawnSync(binaryPath, process.argv.slice(2), {
  stdio: "inherit",
});

if (result.error) {
  console.error(`agburn: failed to launch ${binaryPath}: ${result.error.message}`);
  process.exit(1);
}

if (result.signal) {
  process.kill(process.pid, result.signal);
  process.exit(1);
}

process.exit(result.status ?? 1);
