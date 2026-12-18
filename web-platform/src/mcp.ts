import { generateStoryFilmWithAI, patchFilmProjectLocally } from "./ai_director";
import { hasScope, randomToken } from "./auth";
import type { AuthUser, ByokConfig, Env, FilmRow, VfPackRow } from "./types";

const MCP_TOOLS = [
  {
    name: "platform_whoami",
    description: "Inspect the currently authenticated creator profile, scopes, and credits on tianmadao.com.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "platform_search_packs",
    description: "Search reusable .vfpack pure-vector character rigs (12-bone), background sets, and VFX packs by keyword or style.",
    inputSchema: {
      type: "object",
      properties: {
        query: { type: "string", description: "Keywords or story theme (e.g. 赛博猫武士, 童话公主, 科普宇宙)" },
        category: { type: "string", description: "Optional: character_rig | background_set | vfx | prop | motion" },
      },
    },
  },
  {
    name: "platform_get_pack",
    description: "Fetch metadata and vector payload for a specific .vfpack by id or slug.",
    inputSchema: {
      type: "object",
      properties: { id_or_slug: { type: "string" } },
      required: ["id_or_slug"],
    },
  },
  {
    name: "platform_upload_pack",
    description: "Upload a new reusable .vfpack pure-vector asset pack to the community Lego library.",
    inputSchema: {
      type: "object",
      properties: {
        slug: { type: "string" },
        name: { type: "string" },
        category: { type: "string" },
        style_tag: { type: "string" },
        ai_description: { type: "string" },
        ai_keywords: { type: "array", items: { type: "string" } },
        rig_compatible: { type: "boolean" },
        pack_json: { type: "object" },
      },
      required: ["slug", "name", "category", "style_tag", "pack_json"],
    },
  },
  {
    name: "platform_create_film",
    description: "Generate a complete 60fps pure-vector film from a one-sentence prompt or full short story (auto-picks .vfpack Lego assets).",
    inputSchema: {
      type: "object",
      properties: {
        prompt: { type: "string" },
        channel: { type: "string", description: "auto | fairy_tale | explainer | anime | scifi | ink_myth" },
      },
      required: ["prompt"],
    },
  },
  {
    name: "platform_patch_film",
    description: "Apply a natural-language director edit to an existing film project JSON.",
    inputSchema: {
      type: "object",
      properties: {
        project: { type: "object" },
        instruction: { type: "string" },
      },
      required: ["project", "instruction"],
    },
  },
  {
    name: "platform_publish_film",
    description: "Publish a vectorfilm.scene/v0 film directly to tianmadao.com Discover feed and R2 storage.",
    inputSchema: {
      type: "object",
      properties: {
        title: { type: "string" },
        summary: { type: "string" },
        channel: { type: "string" },
        project: { type: "object" },
        pack_ids: { type: "array", items: { type: "string" } },
        allow_remix: { type: "boolean" },
      },
      required: ["title", "channel", "project"],
    },
  },
  {
    name: "platform_remix_film",
    description: "Fork/Remix an existing public film on tianmadao.com with a new creative twist.",
    inputSchema: {
      type: "object",
      properties: {
        film_id: { type: "string" },
        twist_instruction: { type: "string" },
        new_title: { type: "string" },
      },
      required: ["film_id", "twist_instruction"],
    },
  },
  {
    name: "platform_list_my_films",
    description: "List films published by the currently authenticated creator.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "platform_delete_film",
    description: "Delete a film owned by the currently authenticated creator.",
    inputSchema: {
      type: "object",
      properties: { film_id: { type: "string" } },
      required: ["film_id"],
    },
  },
];

export async function handleMcpJsonRpc(
  env: Env,
  user: AuthUser,
  body: Record<string, unknown>,
  byok: ByokConfig | undefined,
  baseUrl: string
): Promise<Record<string, unknown>> {
  const id = body.id ?? null;
  const method = String(body.method || "");
  const params = (body.params as Record<string, unknown>) || {};

  if (method === "initialize") {
    return {
      jsonrpc: "2.0",
      id,
      result: {
        protocolVersion: "2024-11-05",
        serverInfo: { name: "vectorfilm-tianmadao-platform", version: "0.1.0" },
        capabilities: { tools: {} },
      },
    };
  }

  if (method === "tools/list") {
    return {
      jsonrpc: "2.0",
      id,
      result: { tools: MCP_TOOLS },
    };
  }

  if (method !== "tools/call") {
    return {
      jsonrpc: "2.0",
      id,
      error: { code: -32601, message: `Unsupported MCP method: ${method}` },
    };
  }

  const toolName = String(params.name || "");
  const args = (params.arguments as Record<string, unknown>) || {};

  try {
    let payload: unknown;
    switch (toolName) {
      case "platform_whoami": {
        payload = {
          user,
          platform: baseUrl,
          mcp_endpoint: `${baseUrl}/api/mcp`,
        };
        break;
      }
      case "platform_search_packs": {
        const q = String(args.query || "").trim().toLowerCase();
        const cat = String(args.category || "").trim();
        const { results } = cat
          ? await env.DB.prepare("SELECT * FROM vfpacks WHERE category = ? ORDER BY uses_count DESC LIMIT 30")
              .bind(cat)
              .all<VfPackRow>()
          : await env.DB.prepare("SELECT * FROM vfpacks ORDER BY uses_count DESC LIMIT 30").all<VfPackRow>();
        const rows = (results || []).filter((p) => {
          if (!q) return true;
          return (
            p.name.toLowerCase().includes(q) ||
            p.slug.toLowerCase().includes(q) ||
            p.ai_description.toLowerCase().includes(q) ||
            p.ai_keywords_json.toLowerCase().includes(q)
          );
        });
        payload = { count: rows.length, packs: rows };
        break;
      }
      case "platform_get_pack": {
        const key = String(args.id_or_slug || "");
        const pack = await env.DB.prepare("SELECT * FROM vfpacks WHERE id = ? OR slug = ?")
          .bind(key, key)
          .first<VfPackRow>();
        if (!pack) throw new Error(`Pack not found: ${key}`);
        let content: unknown = null;
        if (!pack.r2_pack_key.startsWith("builtin:")) {
          const obj = await env.ASSETS_BUCKET.get(pack.r2_pack_key);
          if (obj) content = await obj.json();
        }
        payload = { pack, content };
        break;
      }
      case "platform_upload_pack": {
        if (!hasScope(user, "packs:write")) throw new Error("Missing scope: packs:write");
        const slug = String(args.slug || "").trim();
        const name = String(args.name || "").trim();
        const category = String(args.category || "character_rig");
        const styleTag = String(args.style_tag || "universal");
        const aiDesc = String(args.ai_description || name);
        const aiKeywords = Array.isArray(args.ai_keywords) ? args.ai_keywords : [];
        const packJson = args.pack_json as Record<string, unknown>;
        const packId = randomToken("pk", 6);
        const r2Key = `packs/${packId}/pack.vfpack.json`;
        await env.ASSETS_BUCKET.put(r2Key, JSON.stringify(packJson), {
          httpMetadata: { contentType: "application/json" },
        });
        const symCount = Array.isArray(packJson?.symbols) ? packJson.symbols.length : 1;
        const now = Math.floor(Date.now() / 1000);
        await env.DB.prepare(
          `INSERT INTO vfpacks (id, author_id, slug, name, category, style_tag, ai_description, ai_keywords_json, rig_compatible, symbol_count, r2_pack_key, price_credits, uses_count, created_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, 0, ?)`
        )
          .bind(
            packId,
            user.id,
            slug,
            name,
            category,
            styleTag,
            aiDesc,
            JSON.stringify(aiKeywords),
            args.rig_compatible ? 1 : 0,
            symCount,
            r2Key,
            now
          )
          .run();
        payload = { ok: true, id: packId, slug, r2_key: r2Key };
        break;
      }
      case "platform_create_film": {
        if (!hasScope(user, "create")) throw new Error("Missing scope: create");
        const prompt = String(args.prompt || "").trim();
        if (!prompt) throw new Error("prompt is required");
        const channel = typeof args.channel === "string" ? args.channel : undefined;
        payload = await generateStoryFilmWithAI(env, prompt, channel, byok);
        break;
      }
      case "platform_patch_film": {
        if (!hasScope(user, "create")) throw new Error("Missing scope: create");
        const project = args.project as Record<string, unknown>;
        const instruction = String(args.instruction || "");
        payload = patchFilmProjectLocally(project, instruction);
        break;
      }
      case "platform_publish_film": {
        if (!hasScope(user, "publish")) throw new Error("Missing scope: publish");
        const title = String(args.title || "无题作品").trim();
        const summary = String(args.summary || "").trim();
        const channel = String(args.channel || "fairy_tale").trim();
        const project = args.project as Record<string, unknown>;
        const filmId = randomToken("flm", 6);
        const r2Key = `films/${filmId}/scene.vf.json`;
        await env.ASSETS_BUCKET.put(r2Key, JSON.stringify(project), {
          httpMetadata: { contentType: "application/json" },
        });
        const durationSec = Number((project as { duration?: number })?.duration || 12);
        const shotCount = Array.isArray((project as { shots?: unknown[] })?.shots)
          ? (project as { shots: unknown[] }).shots.length
          : 1;
        const now = Math.floor(Date.now() / 1000);
        await env.DB.prepare(
          `INSERT INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, allow_remix, visibility, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, '[]', ?, ?, ?, ?, 'public', ?, ?)`
        )
          .bind(
            filmId,
            user.id,
            title,
            summary,
            channel,
            durationSec,
            shotCount,
            r2Key,
            args.allow_remix === false ? 0 : 1,
            now,
            now
          )
          .run();
        if (Array.isArray(args.pack_ids)) {
          for (const pid of args.pack_ids) {
            await env.DB.prepare("INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES (?, ?)")
              .bind(filmId, String(pid))
              .run();
            await env.DB.prepare("UPDATE vfpacks SET uses_count = uses_count + 1 WHERE id = ?")
              .bind(String(pid))
              .run();
          }
        }
        payload = {
          ok: true,
          film_id: filmId,
          watch_url: `${baseUrl}/?watch=${filmId}`,
          api_scene_url: `${baseUrl}/api/films/${filmId}/scene`,
        };
        break;
      }
      case "platform_remix_film": {
        if (!hasScope(user, "publish")) throw new Error("Missing scope: publish");
        const srcId = String(args.film_id || "");
        const twist = String(args.twist_instruction || "加快节奏");
        const src = await env.DB.prepare("SELECT * FROM films WHERE id = ?").bind(srcId).first<FilmRow>();
        if (!src) throw new Error(`Film not found: ${srcId}`);
        const obj = await env.ASSETS_BUCKET.get(src.r2_scene_key);
        if (!obj) throw new Error("Source scene data not found in R2");
        const srcProj = (await obj.json()) as Record<string, unknown>;
        const patched = patchFilmProjectLocally(srcProj, twist);
        const newId = randomToken("flm", 6);
        const newTitle = String(args.new_title || `${src.title} · Remix`);
        const r2Key = `films/${newId}/scene.vf.json`;
        await env.ASSETS_BUCKET.put(r2Key, JSON.stringify(patched.project), {
          httpMetadata: { contentType: "application/json" },
        });
        const now = Math.floor(Date.now() / 1000);
        const dur = Number((patched.project as { duration?: number }).duration || src.duration_sec);
        await env.DB.prepare(
          `INSERT INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, remix_parent_id, allow_remix, visibility, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 'public', ?, ?)`
        )
          .bind(
            newId,
            user.id,
            newTitle,
            patched.summary,
            src.channel,
            src.tags_json,
            dur,
            src.shot_count,
            r2Key,
            src.id,
            now,
            now
          )
          .run();
        await env.DB.prepare("UPDATE films SET remixes_count = remixes_count + 1 WHERE id = ?")
          .bind(src.id)
          .run();
        payload = { ok: true, film_id: newId, remix_of: src.id, watch_url: `${baseUrl}/?watch=${newId}` };
        break;
      }
      case "platform_list_my_films": {
        const { results } = await env.DB.prepare(
          "SELECT id, title, channel, duration_sec, shot_count, views_count, likes_count, remixes_count, created_at FROM films WHERE author_id = ? ORDER BY created_at DESC LIMIT 50"
        )
          .bind(user.id)
          .all();
        payload = { films: results || [] };
        break;
      }
      case "platform_delete_film": {
        const filmId = String(args.film_id || "");
        const row = await env.DB.prepare("SELECT id, r2_scene_key FROM films WHERE id = ? AND author_id = ?")
          .bind(filmId, user.id)
          .first<{ id: string; r2_scene_key: string }>();
        if (!row) throw new Error("Film not found or not owned by current user");
        await env.DB.prepare("DELETE FROM films WHERE id = ?").bind(filmId).run();
        await env.ASSETS_BUCKET.delete(row.r2_scene_key);
        payload = { ok: true, deleted: filmId };
        break;
      }
      default:
        throw new Error(`Unknown MCP tool: ${toolName}`);
    }

    return {
      jsonrpc: "2.0",
      id,
      result: {
        content: [{ type: "text", text: JSON.stringify(payload, null, 2) }],
      },
    };
  } catch (err) {
    return {
      jsonrpc: "2.0",
      id,
      error: { code: -32000, message: err instanceof Error ? err.message : String(err) },
    };
  }
}
