#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));

const PLATFORM_MAP = {
  "win32:x64": { pkg: "@vectorfilm/cli-win32-x64", bin: "vectorfilm-cli.exe" },
  "darwin:arm64": { pkg: "@vectorfilm/cli-darwin-arm64", bin: "vectorfilm-cli" },
  "darwin:x64": { pkg: "@vectorfilm/cli-darwin-x64", bin: "vectorfilm-cli" },
  "linux:x64": { pkg: "@vectorfilm/cli-linux-x64-gnu", bin: "vectorfilm-cli" },
  "linux:arm64": { pkg: "@vectorfilm/cli-linux-arm64-gnu", bin: "vectorfilm-cli" },
};

function resolveBinary() {
  if (process.env.VECTORFILM_BINARY && fs.existsSync(process.env.VECTORFILM_BINARY)) {
    return process.env.VECTORFILM_BINARY;
  }

  const key = `${process.platform}:${process.arch}`;
  const entry = PLATFORM_MAP[key];
  if (entry) {
    try {
      const pkgJson = require.resolve(`${entry.pkg}/package.json`);
      const binPath = path.join(path.dirname(pkgJson), "bin", entry.bin);
      if (fs.existsSync(binPath)) return binPath;
    } catch {
      // Optional dependency not installed; fall through to local workspace binary
    }
  }

  // Fallback for local monorepo development
  const ext = process.platform === "win32" ? ".exe" : "";
  const localRelease = path.resolve(__dirname, `../../../target/release/vectorfilm-cli${ext}`);
  if (fs.existsSync(localRelease)) return localRelease;

  console.error(
    `[vectorfilm] No prebuilt binary found for ${key}.\n` +
      `Install with optional dependencies enabled, or build from source: cargo build --release -p vectorfilm-cli`
  );
  process.exit(1);
}

const bin = resolveBinary();
const res = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
if (res.error) {
  console.error(`[vectorfilm] Failed to execute ${bin}: ${res.error.message}`);
  process.exit(1);
}
process.exit(res.status ?? 0);
