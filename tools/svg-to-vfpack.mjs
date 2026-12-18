#!/usr/bin/env node
// VectorFilm Standard SVG -> Auto-Rigged .vfpack Pipeline
// Usage: node tools/svg-to-vfpack.mjs <input.svg> <output.vfpack.json> [--id hero_char] [--name "Hero"]
// Automatically parses layered SVG paths/shapes exported from Figma / Illustrator / Inkscape,
// classifies semantic layers by id (hair, eyes, brows, mouth, nose, cloak, ribbon, face, body),
// and auto-attaches VectorFilm engine features: cel_shade, tapered ink strokes, follow_spring, and 2.5D head_turn rig_bind!

import fs from "node:fs";
import path from "node:path";

function parseColor(str) {
  if (!str || str === "none" || str === "transparent") return null;
  str = str.trim();
  if (str.startsWith("#")) {
    let h = str.slice(1);
    if (h.length === 3) h = h.split("").map((c) => c + c).join("");
    if (h.length === 6) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), 255];
    }
    if (h.length === 8) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), parseInt(h.slice(6, 8), 16)];
    }
  }
  const m = str.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/i);
  if (m) {
    return [Number(m[1]), Number(m[2]), Number(m[3]), m[4] !== undefined ? Math.round(Number(m[4]) * 255) : 255];
  }
  return [220, 220, 220, 255];
}

function getAttr(tag, name) {
  const m = tag.match(new RegExp(`\\b${name}\\s*=\\s*["']([^"']*)["']`, "i"));
  return m ? m[1] : null;
}

function shapeToD(tagName, tag) {
  if (tagName === "path") return getAttr(tag, "d") || "";
  if (tagName === "circle") {
    const cx = Number(getAttr(tag, "cx") || 0), cy = Number(getAttr(tag, "cy") || 0), r = Number(getAttr(tag, "r") || 0);
    return `M ${cx - r},${cy} A ${r},${r} 0 1,0 ${cx + r},${cy} A ${r},${r} 0 1,0 ${cx - r},${cy} Z`;
  }
  if (tagName === "ellipse") {
    const cx = Number(getAttr(tag, "cx") || 0), cy = Number(getAttr(tag, "cy") || 0);
    const rx = Number(getAttr(tag, "rx") || 0), ry = Number(getAttr(tag, "ry") || 0);
    return `M ${cx - rx},${cy} A ${rx},${ry} 0 1,0 ${cx + rx},${cy} A ${rx},${ry} 0 1,0 ${cx - rx},${cy} Z`;
  }
  if (tagName === "rect") {
    const x = Number(getAttr(tag, "x") || 0), y = Number(getAttr(tag, "y") || 0);
    const w = Number(getAttr(tag, "width") || 0), h = Number(getAttr(tag, "height") || 0);
    return `M ${x},${y} L ${x + w},${y} L ${x + w},${y + h} L ${x},${y + h} Z`;
  }
  if (tagName === "polygon" || tagName === "polyline") {
    const pts = (getAttr(tag, "points") || "").trim().split(/[\s,]+/).map(Number);
    if (pts.length < 4) return "";
    let d = `M ${pts[0]},${pts[1]}`;
    for (let i = 2; i + 1 < pts.length; i += 2) d += ` L ${pts[i]},${pts[i + 1]}`;
    return tagName === "polygon" ? d + " Z" : d;
  }
  return "";
}

function autoRigLayer(id, d, fillCol, strokeCol, strokeW, zIndex) {
  const low = id.toLowerCase();
  const layer = {
    id,
    parent: null,
    vector_shape: {
      d,
      fill: fillCol ? { kind: "solid", color: fillCol } : null,
      stroke: strokeCol && strokeW > 0 ? { color: strokeCol, width: strokeW, ink: true } : null,
      deforms: [],
    },
    transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: zIndex },
  };

  // Auto-detect semantic slots (e.g. mouth_smile, brows_rage, eyes_shock)
  for (const slotName of ["mouth", "brows", "eyes", "hand"]) {
    const m = low.match(new RegExp(`^${slotName}[_-]([a-z0-9]+)$`));
    if (m) {
      layer.slot = slotName;
      layer.slot_variant = m[1];
    }
  }

  // Auto-attach 2.5D head_turn parallax rig_bind + cel_shade + tapered ink + follow_spring
  if (/face|head|chin/.test(low)) {
    layer.cel_shade = { rim: 0.9, shadow: 0.65 };
    layer.rig_bind = { param: "head_turn", tx: 14, sx: -0.05, abs_sx: true };
  } else if (/eye|pupil|lash/.test(low)) {
    layer.rig_bind = { param: "head_turn", tx: 32 };
  } else if (/brow/.test(low)) {
    layer.rig_bind = { param: "head_turn", tx: 32 };
    if (layer.vector_shape.stroke) layer.vector_shape.stroke.taper = { start: 0.2, peak: 1.35, end: 0.15 };
  } else if (/nose/.test(low)) {
    layer.rig_bind = { param: "head_turn", tx: 40 };
  } else if (/mouth|lip/.test(low)) {
    layer.rig_bind = { param: "head_turn", tx: 32 };
  } else if (/hair|bang|curl/.test(low)) {
    layer.cel_shade = { rim: 0.85, shadow: 0.55 };
    layer.rig_bind = { param: "head_turn", tx: low.includes("back") ? -10 : 18 };
    layer.follow_spring = { lag: 0.08, stiffness: 12, damping: 0.35, lag_rot: 0.45 };
  } else if (/ribbon|bow|earring|tassel/.test(low)) {
    layer.cel_shade = { rim: 0.9, shadow: 0.5 };
    layer.follow_spring = { lag: 0.09, stiffness: 14, damping: 0.3, lag_rot: 0.55 };
  } else if (/cloak|cape|skirt|dress|robe/.test(low)) {
    layer.cel_shade = { rim: 0.85, shadow: 0.75 };
    layer.vector_shape.deforms.push({ kind: "wind_flow", strength: 6, speed: 1.2, anchor_y: 0, span: 240 });
  } else if (/body|torso|collar|crown|sleeve/.test(low)) {
    layer.cel_shade = { rim: 0.85, shadow: 0.7 };
  }

  return layer;
}

export function convertSvgToVfPack(svgText, opts = {}) {
  const id = opts.id || "svg_symbol";
  const name = opts.name || id;
  const vbMatch = svgText.match(/viewBox\s*=\s*["']([^"']+)["']/i);
  const viewBox = vbMatch ? vbMatch[1].trim().split(/[\s,]+/).map(Number) : [0, 0, 512, 512];
  const cx = viewBox[0] + viewBox[2] * 0.5;
  const cy = viewBox[1] + viewBox[3] * 0.5;

  const layers = [
    {
      id: "svg_root",
      parent: null,
      vector_shape: { d: "M 0,0", fill: null, stroke: null },
      transform: { position: [-cx, -cy], scale: [1, 1], rotation: 0, opacity: 1, z: 0 },
    },
  ];

  const regex = /<(path|circle|ellipse|rect|polygon|polyline)\b([^>]*?)\/?>/gi;
  let match;
  let idx = 1;
  const defaultSlots = {};
  while ((match = regex.exec(svgText)) !== null) {
    const tagName = match[1].toLowerCase();
    const attrs = match[2];
    const d = shapeToD(tagName, attrs);
    if (!d) continue;
    const rawId = getAttr(attrs, "id") || `${tagName}_${idx}`;
    const fillCol = parseColor(getAttr(attrs, "fill") || "#d8d8d8");
    const strokeCol = parseColor(getAttr(attrs, "stroke"));
    const strokeW = Number(getAttr(attrs, "stroke-width") || (strokeCol ? 2 : 0));
    const layer = autoRigLayer(rawId, d, fillCol, strokeCol, strokeW, idx++);
    layer.parent = "svg_root";
    if (layer.slot && !defaultSlots[layer.slot]) defaultSlots[layer.slot] = layer.slot_variant;
    layers.push(layer);
  }

  return {
    schema: "vectorfilm.vfpack/v1",
    id,
    name,
    rig_standard: "humanoid_12_25d",
    symbol: {
      id,
      duration: 4.0,
      default_slots: defaultSlots,
      default_rig_params: { head_turn: 0 },
      parts: [],
      layers,
    },
  };
}

// CLI entrypoint
if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"))) {
  const args = process.argv.slice(2);
  if (args.length < 2) {
    console.error("Usage: node tools/svg-to-vfpack.mjs <input.svg> <output.vfpack.json> [--id sym_id] [--name Name]");
    process.exit(1);
  }
  const [inFile, outFile] = args;
  const idIdx = args.indexOf("--id");
  const nameIdx = args.indexOf("--name");
  const svg = fs.readFileSync(inFile, "utf8");
  const pack = convertSvgToVfPack(svg, {
    id: idIdx >= 0 ? args[idIdx + 1] : path.basename(inFile, ".svg"),
    name: nameIdx >= 0 ? args[nameIdx + 1] : path.basename(inFile, ".svg"),
  });
  fs.writeFileSync(outFile, JSON.stringify(pack, null, 2), "utf8");
  console.log(`Auto-rigged ${pack.symbol.layers.length - 1} SVG layers -> ${outFile} (slots: ${Object.keys(pack.symbol.default_slots).join(", ") || "none"})`);
}
