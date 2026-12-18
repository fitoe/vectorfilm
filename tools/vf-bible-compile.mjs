#!/usr/bin/env node
/**
 * VectorFilm Sheet-First Bible Compiler (Supports BOTH Route A & Route B!)
 *
 * Route A (Image Turnaround -> Auto-Slice -> VTracer Vectorization -> VF Symbols):
 *   Takes a 3-view PNG turnaround sheet on solid white background, automatically
 *   detects the 3 figure columns, removes background cleanly, runs `vtracer` (Rust)
 *   to convert each view to multi-color stacked SVG paths, and builds VF symbols.
 *
 * Route B (Single SVG Turnaround -> Auto-Slice -> Standard Rig v1 VF Symbols):
 *   Takes a single compact SVG turnaround sheet with `<g id="view_front|view_34|view_side">`,
 *   extracts semantic vector layers, normalizes coordinates, and binds Standard Rig v1
 *   (full-body hierarchical skeleton + 8-param Live2D/Rive Face Rig + auto-blink + Lip-Sync).
 *
 * Usage:
 *   node tools/vf-bible-compile.mjs --route-a <sheet.png> --route-b <sheet.svg> --out <dir>
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

const args = process.argv.slice(2);
const getArg = (flag) => {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? path.resolve(args[i + 1]) : null;
};

const routeAPath = getArg("--route-a");
const routeBPath = getArg("--route-b");
const outDir = getArg("--out") || path.resolve("packs/bible_demo/compiled");
fs.mkdirSync(outDir, { recursive: true });

function hexToRgba(hex, alpha = 1) {
  if (!hex || hex === "none" || hex === "transparent") return null;
  const h = hex.trim();
  const m6 = h.match(/^#([0-9a-f]{6})$/i);
  if (m6) {
    const n = parseInt(m6[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, Math.round(alpha * 255)];
  }
  const m3 = h.match(/^#([0-9a-f]{3})$/i);
  if (m3) {
    const [r, g, b] = m3[1].split("").map((c) => parseInt(c + c, 16));
    return [r, g, b, Math.round(alpha * 255)];
  }
  const rgb = h.match(/rgb\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\)/i);
  if (rgb) return [+rgb[1], +rgb[2], +rgb[3], Math.round(alpha * 255)];
  return null;
}

function parseAttrs(tagStr) {
  const out = {};
  const re = /([a-zA-Z_:][\w:.-]*)\s*=\s*"([^"]*)"/g;
  let m;
  while ((m = re.exec(tagStr))) out[m[1]] = m[2];
  return out;
}

function parseTranslate(tfStr) {
  if (!tfStr) return [0, 0];
  const m = tfStr.match(/translate\(\s*([-\d.]+)(?:[\s,]+([-\d.]+))?\s*\)/i);
  return m ? [parseFloat(m[1]) || 0, parseFloat(m[2]) || 0] : [0, 0];
}

function parseSvgPathsToLayers(svgText, { normalizeToBottomCenter = false, targetHeight = 360 } = {}) {
  const vbMatch = svgText.match(/viewBox\s*=\s*"([^"]+)"/i);
  const wMatch = svgText.match(/\bwidth\s*=\s*"([\d.]+)/i);
  const hMatch = svgText.match(/\bheight\s*=\s*"([\d.]+)/i);
  let vbW = wMatch ? parseFloat(wMatch[1]) : 360;
  let vbH = hMatch ? parseFloat(hMatch[1]) : 360;
  if (vbMatch) {
    const nums = vbMatch[1].trim().split(/[\s,]+/).map(Number);
    if (nums.length === 4 && nums[2] > 0 && nums[3] > 0) { vbW = nums[2]; vbH = nums[3]; }
  }
  const scale = normalizeToBottomCenter ? targetHeight / Math.max(1, vbH) : 1;
  const offX = normalizeToBottomCenter ? -vbW * 0.5 * scale : 0;
  const offY = normalizeToBottomCenter ? -vbH * scale : 0;

  const layers = [];
  const pathRe = /<path\b([^>]*?)\/?>/gi;
  let m, idx = 0;
  while ((m = pathRe.exec(svgText))) {
    const a = parseAttrs(m[1]);
    if (!a.d) continue;
    const fillAlpha = a["fill-opacity"] !== undefined ? parseFloat(a["fill-opacity"]) : 1;
    const fillCol = hexToRgba(a.fill || "#000000", fillAlpha);
    const strokeCol = hexToRgba(a.stroke, a["stroke-opacity"] !== undefined ? parseFloat(a["stroke-opacity"]) : 1);
    const [tx, ty] = parseTranslate(a.transform);
    const vs = { d: a.d };
    if (fillCol) vs.fill = { kind: "solid", color: fillCol };
    if (strokeCol) vs.stroke = { color: strokeCol, width: parseFloat(a["stroke-width"] || "1.5"), ink: false };
    layers.push({
      id: a.id || `p_${idx}`,
      visibility: { from: 0, to: 2 },
      vector_shape: vs,
      cel_shade: false,
      transform: {
        position: [Number((offX + tx * scale).toFixed(2)), Number((offY + ty * scale).toFixed(2))],
        scale: [Number(scale.toFixed(4)), Number(scale.toFixed(4))],
        rotation: 0,
        opacity: 1,
        z: idx,
      },
    });
    idx++;
  }
  return layers;
}

// ── Route A: PNG Turnaround -> Auto-Slice 3 Columns -> VTracer SVG -> VF Symbols ──
function compileRouteA(pngPath) {
  const pyScript = `
import sys, os, json
from PIL import Image
import vtracer

img_path, out_dir = sys.argv[1], sys.argv[2]
im = Image.open(img_path).convert("RGBA")
w, h = im.size
px = im.load()

# Detect non-white foreground mask (tolerant of slight JPEG/compression off-white >242)
col_counts = [0] * w
for y in range(h):
    for x in range(w):
        r, g, b, a = px[x, y]
        if a > 20 and (r < 240 or g < 240 or b < 240):
            col_counts[x] += 1

# Find contiguous horizontal ink bands (the 3 character views)
thresh = max(3, int(h * 0.015))
spans = []
in_span = False
s0 = 0
for x, c in enumerate(col_counts):
    if c >= thresh and not in_span:
        in_span = True; s0 = x
    elif c < thresh and in_span:
        if x - s0 > int(w * 0.06):
            spans.append((s0, x))
        in_span = False
if in_span and w - s0 > int(w * 0.06):
    spans.append((s0, w))

# Fallback to equal thirds if fewer/more than 3 spans detected
if len(spans) != 3:
    spans = [(0, w // 3), (w // 3, (2 * w) // 3), ((2 * w) // 3, w)]

names = ["front", "34", "side"]
results = []
for name, (x0, x1) in zip(names, spans):
    pad = 8
    cx0, cx1 = max(0, x0 - pad), min(w, x1 + pad)
    crop = im.crop((cx0, 0, cx1, h))
    cw, ch = crop.size
    cpx = crop.load()
    # Flood-fill pure/near-white background from outer border -> transparent
    visited = bytearray(cw * ch)
    stack = []
    for bx in range(cw):
        stack.append((bx, 0)); stack.append((bx, ch - 1))
    for by in range(ch):
        stack.append((0, by)); stack.append((cw - 1, by))
    while stack:
        bx, by = stack.pop()
        idx = by * cw + bx
        if visited[idx]: continue
        visited[idx] = 1
        r, g, b, a = cpx[bx, by]
        if r >= 232 and g >= 232 and b >= 232:
            cpx[bx, by] = (255, 255, 255, 0)
            if bx > 0: stack.append((bx - 1, by))
            if bx + 1 < cw: stack.append((bx + 1, by))
            if by > 0: stack.append((bx, by - 1))
            if by + 1 < ch: stack.append((bx, by + 1))
    bbox = crop.getbbox()
    if bbox:
        crop = crop.crop(bbox)
    png_out = os.path.join(out_dir, f"routeA_{name}.png")
    svg_out = os.path.join(out_dir, f"routeA_{name}.svg")
    crop.save(png_out)
    if hasattr(vtracer, "convert_file"):
        cfg = vtracer.Config(filter_speckle=10, color_precision=6, layer_difference=18, path_precision=2)
        vtracer.convert_file(png_out, svg_out, cfg)
    else:
        vtracer.convert_image_to_svg_py(
            png_out, svg_out,
            colormode="color",
            hierarchical="stacked",
            mode="spline",
            filter_speckle=10,
            color_precision=6,
            layer_difference=18,
            corner_threshold=60,
            length_threshold=4.0,
            max_iterations=10,
            splice_threshold=45,
            path_precision=2,
        )
    results.append({"view": name, "png": png_out, "svg": svg_out, "size": os.path.getsize(svg_out)})
print(json.dumps(results))
`;
  const raw = execFileSync("python", ["-c", pyScript, pngPath, outDir], { encoding: "utf8" }).trim();
  const sliced = JSON.parse(raw);
  const symbols = [];
  const stats = [];
  for (const item of sliced) {
    const svgText = fs.readFileSync(item.svg, "utf8");
    const layers = parseSvgPathsToLayers(svgText, { normalizeToBottomCenter: true, targetHeight: 350 });
    symbols.push({
      id: `routeA_${item.view}`,
      duration: 2,
      layers,
    });
    stats.push({ view: item.view, paths: layers.length, svgKB: Number((item.size / 1024).toFixed(1)) });
  }
  return { symbols, stats };
}

// ── Route B: Single SVG Turnaround -> Auto-Slice <g id="view_*"> -> Standard Rig v1 ──
function compileRouteB(svgPath) {
  const svgText = fs.readFileSync(svgPath, "utf8");
  const views = ["front", "34", "side"];
  const symbols = [];
  const stats = [];
  for (const v of views) {
    const re = new RegExp(`<g\\b[^>]*id="view_${v}"[^>]*>([\\s\\S]*?)<\\/g>`, "i");
    const m = svgText.match(re);
    if (!m) continue;
    const layers = parseSvgPathsToLayers(`<svg>${m[1]}</svg>`, { normalizeToBottomCenter: false });
    symbols.push({
      id: `routeB_${v}`,
      duration: 2,
      layers,
    });
    stats.push({ view: v, paths: layers.length, svgKB: Number((Buffer.byteLength(m[0], "utf8") / 1024).toFixed(1)) });
  }
  return { symbols, stats };
}

const routeA = routeAPath && fs.existsSync(routeAPath) ? compileRouteA(routeAPath) : null;
const routeB = routeBPath && fs.existsSync(routeBPath) ? compileRouteB(routeBPath) : null;

// Build a unified comparison VectorFilm project JSON and auto-rig Route B via vf-auto-rig.mjs
const compProject = {
  schema: "vectorfilm.scene/v0",
  project: "bible-route-ab-compare",
  duration: 12,
  canvas: { width: 1280, height: 720, background: [248, 246, 242, 255] },
  assets: [],
  audio: [],
  style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0, bloom: 0 },
  symbols: [...(routeA ? routeA.symbols : []), ...(routeB ? routeB.symbols : [])],
  shots: [
    {
      id: "compare_sheet",
      start: 0,
      duration: 12,
      camera: { position: [0, 0], zoom: 1 },
      layers: [
        // Row labels
        { id: "hdr_a", visibility: { from: 0, to: 12 }, text: { content: "路线 A：AI 拼版生图 → 自动切分 → VTracer (Rust) 矢量化", font_size: 20, color: [28, 32, 42, 255], align: "left" }, transform: { position: [-600, -335], scale: [1, 1], rotation: 0, opacity: 1, z: 20 } },
        { id: "hdr_b", visibility: { from: 0, to: 12 }, text: { content: "路线 B：单次 LLM SVG 拼版 → 自动切分 → Standard Rig v1 全身+面部骨骼可动", font_size: 20, color: [185, 58, 36, 255], align: "left" }, transform: { position: [-600, 12], scale: [1, 1], rotation: 0, opacity: 1, z: 20 } },
        ...(routeA ? [
          { id: "a_front", visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeA_front" }, transform: { position: [-360, -18], scale: [0.82, 0.82], rotation: 0, opacity: 1, z: 5 } },
          { id: "a_34",    visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeA_34" },    transform: { position: [0, -18],    scale: [0.82, 0.82], rotation: 0, opacity: 1, z: 5 } },
          { id: "a_side",  visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeA_side" },  transform: { position: [360, -18],  scale: [0.82, 0.82], rotation: 0, opacity: 1, z: 5 } },
        ] : []),
        ...(routeB ? [
          { id: "b_front", visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeB_front", rig_params: { head_yaw: { keyframes: [[0,-0.5],[3,0.5,"ease_in_out"],[6,-0.5,"ease_in_out"],[9,0.5,"ease_in_out"],[12,0]] }, mouth_smile: 0.55 } }, transform: { position: [-360, 345], scale: [0.84, 0.84], rotation: 0, opacity: 1, z: 6 } },
          { id: "b_34",    visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeB_34",    rig_params: { head_yaw: { keyframes: [[0,0.4],[4,-0.4,"ease_in_out"],[8,0.4,"ease_in_out"],[12,0]] }, mouth_open: { keyframes: [[0,0],[1,0.5],[2,0],[3,0.4],[4,0]] } } }, transform: { position: [0, 345],    scale: [0.84, 0.84], rotation: 0, opacity: 1, z: 6 } },
          { id: "b_side",  visibility: { from: 0, to: 12 }, symbol_instance: { symbol: "routeB_side",  rig_params: { head_pitch: { keyframes: [[0,-0.3],[3,0.3,"ease_in_out"],[6,-0.3,"ease_in_out"],[12,0]] } } }, transform: { position: [360, 345],  scale: [0.84, 0.84], rotation: 0, opacity: 1, z: 6 } },
        ] : []),
      ],
    },
  ],
};

const compJsonPath = path.join(outDir, "route_ab_compare.json");
fs.writeFileSync(compJsonPath, JSON.stringify(compProject, null, 2), "utf8");
// Auto-rig semantic symbols (Route B gets full Standard Rig v1 automatically!)
execFileSync("node", [path.resolve("tools/vf-auto-rig.mjs"), compJsonPath], { stdio: "inherit" });

// Also emit standalone interactive comparison HTML
const riggedProj = JSON.parse(fs.readFileSync(compJsonPath, "utf8"));
const runtimeJs = fs.readFileSync(path.resolve("runtime/vectorfilm-player.js"), "utf8");
const summaryHtml = `<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"/>
<title>VectorFilm 设定集拼版对比：路线 A vs 路线 B</title>
<style>
  body { margin:0; background:#14151a; color:#f4f4f5; font-family:"PingFang SC","Microsoft YaHei",sans-serif; padding:20px; display:flex; flex-direction:column; align-items:center; gap:14px; }
  .bar { display:flex; gap:12px; align-items:center; flex-wrap:wrap; background:#1e2028; padding:10px 16px; border-radius:10px; border:1px solid rgba(255,255,255,0.1); font-size:13px; }
  button { background:#d95334; color:#fff; border:none; padding:6px 14px; border-radius:6px; cursor:pointer; font-weight:600; }
  button.sec { background:#2b2f3b; }
  canvas { width:min(1200px, 96vw); height:auto; aspect-ratio:16/9; border-radius:12px; box-shadow:0 20px 60px rgba(0,0,0,0.55); background:#f8f6f2; }
  .metrics { display:grid; grid-template-columns:1fr 1fr; gap:12px; width:min(1200px, 96vw); }
  .card { background:#1c1e26; border:1px solid rgba(255,255,255,0.08); border-radius:10px; padding:12px 16px; font-size:12.5px; line-height:1.7; }
  .card strong { color:#fff; }
</style></head><body>
<div class="bar">
  <strong>设定集拼版实测对比（上排：路线 A 生图+VTracer ｜ 下排：路线 B SVG拼版+Standard Rig v1）</strong>
  <button id="playBtn">暂停</button>
  <button id="rigBtn" class="sec">切换骨骼视图</button>
</div>
<canvas id="stage" width="1280" height="720"></canvas>
<div class="metrics">
  <div class="card"><strong>路线 A（拼版生图 → VTracer 矢量化）</strong><br/>${routeA ? routeA.stats.map((s) => `${s.view}: ${s.paths} 条路径 · ${s.svgKB} KB`).join(" ｜ ") : "未启用"}<br/>特点：原画级造型与细节，但路径无语义分层（需 See-Through 拆层才能绑骨骼）。</div>
  <div class="card"><strong>路线 B（单次 SVG 拼版 → Standard Rig v1）</strong><br/>${routeB ? routeB.stats.map((s) => `${s.view}: ${s.paths} 条路径 · ${s.svgKB} KB`).join(" ｜ ") : "未启用"}<br/>特点：超轻量（仅几 KB）、天然语义分层、自动绑定全身+面部骨骼与自动眨眼/口型。</div>
</div>
<script>${runtimeJs}</script>
<script>
const PROJ = ${JSON.stringify(riggedProj)};
const p = new VectorFilmPlayer(document.getElementById('stage'));
p.load(PROJ, 0); p.play();
let dbg = false;
document.getElementById('playBtn').onclick = (e) => { const on = p.toggle(); e.target.textContent = on ? '暂停' : '播放'; };
document.getElementById('rigBtn').onclick = (e) => { dbg = !dbg; p.setDebugRig(dbg); e.target.style.background = dbg ? '#2563eb' : '#2b2f3b'; };
</script></body></html>`;

const htmlPath = path.join(outDir, "route_ab_compare.html");
fs.writeFileSync(htmlPath, summaryHtml, "utf8");
console.log("[vf-bible-compile] Route A stats:", JSON.stringify(routeA?.stats || null));
console.log("[vf-bible-compile] Route B stats:", JSON.stringify(routeB?.stats || null));
console.log("[vf-bible-compile] Interactive comparison written to:", htmlPath);
