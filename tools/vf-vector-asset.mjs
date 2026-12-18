#!/usr/bin/env node
/**
 * VectorFilm Pluggable Pure-Vector Asset Pipeline (`vf-vector-asset.mjs`)
 *
 * Bridges industry-standard pure-vector asset sources into `vectorfilm.vfpack/v1`:
 *   1. `--provider recraft` : Recraft V3/V4 Native Vector API (true multi-path SVG + `style_id` consistency, BYOK via RECRAFT_API_KEY)
 *   2. `--provider vtracer` : Open-source Rust VTracer high-precision raster -> pure-vector SVG tracer (local CLI or Python `vtracer`)
 *   3. `--provider svg`     : Direct import of any designer `.svg` (Figma, Illustrator, Storyset, unDraw, OpenPeeps)
 *
 * Usage:
 *   RECRAFT_API_KEY=sk-... node tools/vf-vector-asset.mjs --provider recraft --prompt "storybook red apple, flat vector" --id poison_apple [--style-id <uuid>]
 *   node tools/vf-vector-asset.mjs --provider vtracer --input art.png --id hero_bg [--mode spline] [--colormode color]
 *   node tools/vf-vector-asset.mjs --provider svg --input icon.svg --id magic_mirror [--width 360] [--anchor bottom_center]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log([
    "Usage:",
    "  node tools/vf-vector-asset.mjs --provider recraft --prompt <text> --id <id> [--style vector_illustration] [--style-id <uuid>] [--substyle <name>]",
    "  node tools/vf-vector-asset.mjs --provider vtracer --input <image.png> --id <id> [--mode spline|polygon] [--colormode color|binary]",
    "  node tools/vf-vector-asset.mjs --provider svg --input <file.svg> --id <id> [--width 320] [--anchor bottom_center|center]",
  ].join("\n"));
  process.exit(0);
}

const getArg = (flag, def = null) => {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? args[i + 1] : def;
};

const provider = (getArg("--provider", "svg") || "svg").toLowerCase();
const id = getArg("--id", "vector_asset").replace(/[^\w-]/g, "_");
const width = getArg("--width", "360");
const anchor = getArg("--anchor", "bottom_center");
const outDir = path.resolve(getArg("--out-dir", "packs/svg"));
const outPack = path.resolve(getArg("--out", path.join(outDir, `${id}.vfpack.json`)));
const svgOut = path.join(outDir, `${id}.svg`);
fs.mkdirSync(outDir, { recursive: true });

async function generateViaRecraft() {
  const apiKey = getArg("--api-key", process.env.RECRAFT_API_KEY);
  const prompt = getArg("--prompt");
  if (!apiKey) {
    throw new Error("Missing Recraft API key. Set RECRAFT_API_KEY env var or pass --api-key <key>.");
  }
  if (!prompt) {
    throw new Error("Missing --prompt for Recraft vector generation.");
  }
  const style = getArg("--style", "vector_illustration");
  const substyle = getArg("--substyle", null);
  const styleId = getArg("--style-id", null);
  const model = getArg("--model", "recraftv3");
  const size = getArg("--size", "1024x1024");

  const body = {
    prompt,
    model,
    size,
    response_format: "url",
    ...(styleId ? { style_id: styleId } : { style, ...(substyle ? { substyle } : {}) }),
  };

  console.log(`[vf-vector-asset] Calling Recraft API (${model}, ${styleId ? `style_id=${styleId}` : style})...`);
  const res = await fetch("https://external.api.recraft.ai/v1/images/generations", {
    method: "POST",
    headers: {
      Authorization: `Bearer ${apiKey}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    const errText = await res.text();
    throw new Error(`Recraft API HTTP ${res.status}: ${errText.slice(0, 300)}`);
  }
  const data = await res.json();
  const url = data?.data?.[0]?.url;
  if (!url) throw new Error("Recraft API returned no image URL.");
  const svgRes = await fetch(url);
  if (!svgRes.ok) throw new Error(`Failed to download Recraft SVG: HTTP ${svgRes.status}`);
  const svgText = await svgRes.text();
  if (!svgText.includes("<svg")) {
    throw new Error("Recraft output is not an SVG — ensure style is `vector_illustration` or a vector `style_id`.");
  }
  fs.writeFileSync(svgOut, svgText, "utf8");
  console.log(`[vf-vector-asset] Saved native Recraft SVG -> ${svgOut} (${(svgText.length / 1024).toFixed(1)} KB)`);
  return svgOut;
}

function convertViaVTracer() {
  const input = getArg("--input");
  if (!input || !fs.existsSync(path.resolve(input))) {
    throw new Error(`Missing or unreadable --input raster image: ${input}`);
  }
  const absIn = path.resolve(input);
  const mode = getArg("--mode", "spline");
  const colormode = getArg("--colormode", "color");
  const filterSpeckle = getArg("--speckle", "6");
  const colorPrecision = getArg("--color-precision", "6");
  const layerDiff = getArg("--layer-diff", "24");

  // 1. Try native Rust `vtracer` CLI first
  const hasCli = spawnSync("vtracer", ["--version"], { stdio: "ignore" }).status === 0;
  if (hasCli) {
    execFileSync("vtracer", [
      "--input", absIn, "--output", svgOut,
      "--colormode", colormode, "--mode", mode,
      "--filter_speckle", filterSpeckle, "--color_precision", colorPrecision,
      "--layer_difference", layerDiff,
    ], { stdio: "inherit" });
    console.log(`[vf-vector-asset] VTracer CLI converted -> ${svgOut}`);
    return svgOut;
  }

  // 2. Fallback to Python `vtracer` package (`pip install vtracer`)
  const pyCheck = spawnSync("python", ["-c", "import vtracer"], { stdio: "ignore" }).status === 0;
  if (pyCheck) {
    const pyScript = [
      "import sys, vtracer",
      "vtracer.convert_image_to_svg_py(sys.argv[1], sys.argv[2], colormode=sys.argv[3], hierarchical='stacked', mode=sys.argv[4], filter_speckle=int(sys.argv[5]), color_precision=int(sys.argv[6]), layer_difference=int(sys.argv[7]))",
    ].join("\n");
    execFileSync("python", ["-c", pyScript, absIn, svgOut, colormode, mode, filterSpeckle, colorPrecision, layerDiff], { stdio: "inherit" });
    console.log(`[vf-vector-asset] Python vtracer converted -> ${svgOut}`);
    return svgOut;
  }

  throw new Error(
    "VTracer is not installed locally. Install the official Rust CLI (`cargo install vtracer`) or Python binding (`pip install vtracer`), then re-run."
  );
}

let resolvedSvg = null;
if (provider === "recraft") {
  resolvedSvg = await generateViaRecraft();
} else if (provider === "vtracer") {
  resolvedSvg = convertViaVTracer();
} else if (provider === "svg") {
  const input = getArg("--input");
  if (!input || !fs.existsSync(path.resolve(input))) {
    throw new Error(`Missing or unreadable --input SVG file: ${input}`);
  }
  resolvedSvg = path.resolve(input);
} else {
  throw new Error(`Unknown --provider "${provider}". Use: recraft | vtracer | svg`);
}

// Import resulting pure-vector SVG cleanly into a normalized `.vfpack.json`
execFileSync("node", [
  path.resolve("tools/vf-import-svg-pack.mjs"),
  resolvedSvg,
  "--id", id,
  "--width", String(width),
  "--anchor", anchor,
  "--out", outPack,
], { stdio: "inherit" });

console.log(`[vf-vector-asset] Ready pure-vector pack -> ${outPack}`);
