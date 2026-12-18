#!/usr/bin/env node
// VectorFilm Validator CLI
// Usage:
//   node tools/vf-qa.mjs <file.json> --strict-core   (Engine-neutral technical validation only: zero aesthetic opinions)
//   node tools/vf-qa.mjs <file.json> [--min-score 80] [--json]  (Optional external aesthetic QA plugin mode)

import fs from "node:fs";
import path from "node:path";

function isCharacterSymbol(sym) {
  const ids = (sym.layers || []).map((l) => String(l.id || "").toLowerCase());
  const hasHead = ids.some((id) => /head|face|helmet|hood/.test(id));
  const hasBody = ids.some((id) => /body|torso|bodice|armor|hanfu|skirt|cloak|cape/.test(id));
  return hasHead && hasBody;
}

function validateSymbol(sym, issues, strictCore = false) {
  const layers = Array.isArray(sym.layers) ? sym.layers : [];
  const parts = Array.isArray(sym.parts) ? sym.parts : [];
  const totalCount = layers.length + parts.length;
  if (totalCount === 0) {
    issues.push({
      severity: "error",
      code: "empty_symbol",
      target: sym.id,
      message: `Symbol '${sym.id}' has zero layers and zero parts.`,
      hint: "Add vector layers or parts before using this symbol.",
    });
    return;
  }

  const byId = new Set(layers.map((l) => l.id));
  for (const l of layers) {
    if (l.masked_by && !byId.has(l.masked_by)) {
      issues.push({
        severity: "error",
        code: "dangling_mask_ref",
        target: `${sym.id}.${l.id}`,
        message: `Layer '${l.id}' references missing mask '${l.masked_by}'.`,
        hint: "Ensure the mask layer exists in the same symbol with is_mask: true.",
      });
    }
    if (l.parent && !byId.has(l.parent)) {
      issues.push({
        severity: "error",
        code: "dangling_parent_ref",
        target: `${sym.id}.${l.id}`,
        message: `Layer '${l.id}' references missing parent '${l.parent}'.`,
        hint: "Fix or remove the broken parent reference.",
      });
    }
    // Engine-neutral IK / Geometry Sanity Checks (active even in --strict-core!)
    const ik = l.vector_shape?.ik_skin;
    if (ik) {
      if ((ik.l1 ?? 0) <= 0 || (ik.l2 ?? 0) <= 0) {
        issues.push({
          severity: "error",
          code: "invalid_ik_bone_length",
          target: `${sym.id}.${l.id}`,
          message: `IK chain '${l.id}' has non-positive bone lengths (l1=${ik.l1}, l2=${ik.l2}).`,
          hint: "Set positive l1 and l2 lengths.",
        });
      }
      if (ik.gait && /arm|sleeve|hand/i.test(String(l.id))) {
        issues.push({
          severity: "error",
          code: "gait_on_arm_layer",
          target: `${sym.id}.${l.id}`,
          message: `Foot gait solver is attached to arm layer '${l.id}', which causes unnatural circular arm motion.`,
          hint: "Use keyframed pendulum rotation or elbow target IK for arms instead of foot gait.",
        });
      }
      if (ik.gait && Array.isArray(ik.root)) {
        const reach = (ik.l1 || 0) + (ik.l2 || 0);
        const groundDist = Math.abs((ik.gait.ground_y ?? (ik.root[1] + reach - 8)) - ik.root[1]);
        if (groundDist > reach * 1.05) {
          issues.push({
            severity: "warning",
            code: "ik_gait_overstretch",
            target: `${sym.id}.${l.id}`,
            message: `IK gait ground_y distance (${groundDist.toFixed(1)}) exceeds l1+l2 (${reach.toFixed(1)}).`,
            hint: "Increase l1+l2 or raise ground_y so the knee can bend naturally.",
          });
        }
      }
    }
  }

  if (!strictCore && isCharacterSymbol(sym)) {
    const ids = layers.map((l) => String(l.id || "").toLowerCase());
    const hasEyes = ids.some((id) => /eye|visor|pupil|lash|feature/.test(id));
    const hasMouth = ids.some((id) => /mouth|lip|beak|visor|beard/.test(id));
    const hasCel = layers.some((l) => !!l.cel_shade);
    const drawableCount = layers.filter((l) => l.vector_shape?.d && l.vector_shape.d !== "M 0,0" || l.vector_shape?.ik_skin || l.vector_shape?.chain_skin).length;

    if (!hasEyes) {
      issues.push({
        severity: "error",
        code: "missing_eyes",
        target: sym.id,
        message: `Character symbol '${sym.id}' has no eyes/visor layer (risk of faceless placeholder).`,
        hint: "Add eyes/visor layers (e.g. eye_l, eye_r, or visor_scan) to meet character quality contract.",
      });
    }
    if (!hasMouth) {
      issues.push({
        severity: "warning",
        code: "missing_mouth",
        target: sym.id,
        message: `Character symbol '${sym.id}' has no mouth/lips/visor layer.`,
        hint: "Add mouth/lips layers (ideally with slot variants) for expressive acting and lip-sync.",
      });
    }
    if (drawableCount < 8) {
      issues.push({
        severity: "warning",
        code: "low_detail_character",
        target: sym.id,
        message: `Character symbol '${sym.id}' only has ${drawableCount} drawable vector layers (recommended >= 8 for commercial quality).`,
        hint: "Add layered hair, collar/folds, cel shadows, or accessories to avoid stick-figure appearance.",
      });
    }
    if (!hasCel) {
      issues.push({
        severity: "info",
        code: "missing_cel_shade",
        target: sym.id,
        message: `Character symbol '${sym.id}' has no cel_shade layers; it will not react to shot scene_light.`,
        hint: "Enable cel_shade on main body/face/hair layers or set project.style_profile.default_cel_shade.",
      });
    }
  }
}

export function auditVectorFilmAsset(doc, opts = {}) {
  const strictCore = !!opts.strictCore;
  const issues = [];
  const isPack = doc?.schema?.startsWith("vectorfilm.vfpack") || (!!doc?.symbol && !doc?.shots);
  const symbols = [];
  if (Array.isArray(doc?.symbols)) symbols.push(...doc.symbols);
  if (doc?.symbol) symbols.push(doc.symbol);

  for (const sym of symbols) validateSymbol(sym, issues, strictCore);

  if (!isPack) {
    const symSet = new Set(symbols.map((s) => s.id));
    const stageMap = new Map();
    if (Array.isArray(doc?.stages)) {
      for (const st of doc.stages) if (st?.id) stageMap.set(st.id, st);
    } else if (doc?.stages && typeof doc.stages === "object") {
      for (const [k, st] of Object.entries(doc.stages)) if (st) stageMap.set(k, st);
    }

    if (!Array.isArray(doc?.shots) || doc.shots.length === 0) {
      issues.push({
        severity: "error",
        code: "no_shots",
        target: "project",
        message: "Scene project contains no shots.",
        hint: "Add at least one shot to project.shots.",
      });
    } else if (doc.shots.length >= 3 && symbols.length === 0) {
      issues.push({
        severity: "error",
        code: "missing_shared_symbols",
        target: "project.symbols",
        message: `Multi-shot story (${doc.shots.length} shots) defines 0 shared symbols — high risk of inconsistent characters across shots.`,
        hint: "Define reusable character/prop symbols in project.symbols and instantiate them via symbol_instance.",
      });
    } else {
      for (const shot of doc.shots) {
        if (shot.stage && !stageMap.has(shot.stage)) {
          issues.push({
            severity: "error",
            code: "missing_stage_ref",
            target: shot.id,
            message: `Shot '${shot.id}' references missing stage '${shot.stage}'.`,
            hint: "Define the stage in project.stages or remove shot.stage.",
          });
        }
        const stageLayers = shot.stage && stageMap.has(shot.stage) ? (stageMap.get(shot.stage).layers || []) : [];
        const stageIds = new Set(stageLayers.map((l) => l.id));
        if (shot.overrides) {
          for (const ovId of Object.keys(shot.overrides)) {
            if (!stageIds.has(ovId)) {
              issues.push({
                severity: "warning",
                code: "unknown_override_target",
                target: `${shot.id}.${ovId}`,
                message: `Shot '${shot.id}' override targets '${ovId}', which is not in stage '${shot.stage}'.`,
                hint: "Check layer ID spelling in stage.layers.",
              });
            }
          }
        }
        const allLayers = [...stageLayers, ...(shot.layers || []), ...(shot.extra_layers || [])];
        const effGroundY = shot.ground_y ?? (shot.stage && stageMap.has(shot.stage) ? stageMap.get(shot.stage).ground_y : undefined);
        for (const l of allLayers) {
          if (l.symbol_instance?.symbol && !symSet.has(l.symbol_instance.symbol)) {
            issues.push({
              severity: "error",
              code: "missing_symbol_ref",
              target: `${shot.id}.${l.id}`,
              message: `Layer '${l.id}' references undefined symbol '${l.symbol_instance.symbol}'.`,
              hint: "Include the symbol in project.symbols.",
            });
          }
          // Framework Pre-Flight Gate 1: prevent black frames from stale visibility.to < shot.duration
          if (l.visibility && typeof l.visibility.to === "number" && (l.visibility.from || 0) <= 0.05 && l.visibility.to < (shot.duration || 0) - 0.15) {
            issues.push({
              severity: "error",
              code: "short_visibility_black_frame",
              target: `${shot.id}.${l.id}`,
              message: `Layer '${l.id}' visibility ends at ${l.visibility.to}s before shot ends (${shot.duration}s), risking black frames.`,
              hint: "Omit `visibility` (auto-spans full shot) or extend `visibility.to` to shot.duration.",
            });
          }
          // Framework Pre-Flight Gate 2: grounded actor requires stage/shot ground_y
          if (l.ground && typeof effGroundY !== "number") {
            issues.push({
              severity: "error",
              code: "missing_stage_ground_y",
              target: `${shot.id}.${l.id}`,
              message: `Layer '${l.id}' sets ground=true, but shot/stage '${shot.id}' defines no ground_y.`,
              hint: "Add `ground_y` (e.g. 600) to the stage or shot.",
            });
          }
        }
      }
    }

    // Framework Pre-Flight Gate 3: voice tracks must not exceed project duration
    if (Array.isArray(doc.audio)) {
      const totalDur = Number(doc.duration || 0);
      for (const tr of doc.audio) {
        if ((tr.kind || "") === "voice" && typeof tr.duration === "number" && (tr.start || 0) + tr.duration > totalDur + 0.25) {
          issues.push({
            severity: "warning",
            code: "voice_exceeds_duration",
            target: `audio.${tr.id}`,
            message: `Voice track '${tr.id}' ends at ${((tr.start || 0) + tr.duration).toFixed(2)}s > project duration ${totalDur}s.`,
            hint: "Use Audio-First compilation (tools/vf-director-compile.mjs) so shot durations derive from audio.",
          });
        }
      }
    }

    if (!strictCore && !doc?.style_profile) {
      issues.push({
        severity: "info",
        code: "missing_style_profile",
        target: "project",
        message: "Project has no top-level style_profile.",
        hint: "Add style_profile (stroke_scale, force_ink, grain, bloom) to harmonize mixed external assets.",
      });
    }
  }

  let score = 100;
  for (const it of issues) {
    if (it.severity === "error") score -= 18;
    else if (it.severity === "warning") score -= 7;
    else score -= 2;
  }
  score = Math.max(0, Math.min(100, score));
  const grade = score >= 90 ? "A" : score >= 80 ? "B" : score >= 65 ? "C" : "D";
  const errors = issues.filter((i) => i.severity === "error").length;

  return { ok: errors === 0 && score >= 80, score, grade, errors, warnings: issues.filter((i) => i.severity === "warning").length, issues };
}

// CLI entrypoint
if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"))) {
  const args = process.argv.slice(2);
  if (args.length < 1) {
    console.error("Usage: node tools/vf-qa.mjs <file.json> [--json] [--min-score 80]");
    process.exit(1);
  }
  const file = args[0];
  const asJson = args.includes("--json");
  const strictCore = args.includes("--strict-core");
  const minIdx = args.indexOf("--min-score");
  const minScore = minIdx >= 0 ? Number(args[minIdx + 1]) : 80;
  const doc = JSON.parse(fs.readFileSync(file, "utf8"));
  const report = auditVectorFilmAsset(doc, { strictCore });
  const passed = report.errors === 0 && (strictCore || report.score >= minScore);

  if (asJson) {
    console.log(JSON.stringify({ file, passed, ...report }, null, 2));
  } else {
    console.log(`[VF-QA] ${path.basename(file)} -> ${passed ? "PASS" : "FAIL"} | Score: ${report.score}/100 (${report.grade}) | Errors: ${report.errors}, Warnings: ${report.warnings}`);
    for (const it of report.issues) {
      console.log(`  [${it.severity.toUpperCase()}] ${it.code} @ ${it.target}: ${it.message}`);
    }
  }
  process.exit(passed ? 0 : 1);
}
