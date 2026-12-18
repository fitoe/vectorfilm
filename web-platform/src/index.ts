import { Hono } from "hono";
import { cors } from "hono/cors";
import {
  compileBeatsToProject,
  generateStoryFilmWithAI,
  patchFilmProjectLocally,
} from "./ai_director";
import { randomToken, randomUserCode, resolveAuthUser, sha256Hex } from "./auth";
import { handleMcpJsonRpc } from "./mcp";
import type { ByokConfig, Env, FilmRow, VfPackRow } from "./types";

interface AppEnv {
  Bindings: Env & { PUBLIC_BASE_URL?: string };
}

const app = new Hono<AppEnv>();

app.use("/api/*", cors());

function getOrigin(reqUrl: string, configuredBase?: string): string {
  const u = new URL(reqUrl);
  if (u.hostname === "127.0.0.1" || u.hostname === "localhost") {
    return u.origin;
  }
  return configuredBase || "https://tianmadao.com";
}

function readByokHeaders(headers: Headers): ByokConfig | undefined {
  const apiKey = headers.get("x-ai-key") || undefined;
  const baseUrl = headers.get("x-ai-base-url") || undefined;
  const model = headers.get("x-ai-model") || undefined;
  if (!apiKey) return undefined;
  return { apiKey, baseUrl, model };
}

/** Ensures 4 curated multi-genre starter films exist in D1 + R2 on first boot */
async function ensureStarterFilms(env: Env) {
  const countRow = await env.DB.prepare("SELECT COUNT(*) as c FROM films").first<{ c: number }>();
  if (countRow && countRow.c > 0) return;

  const starters = [
    {
      id: "flm_snow_white_demo",
      title: "白雪公主与七个小矮人 · 纯矢量童话",
      summary: "冬天雪地三滴血的许愿、魔镜的嫉妒与森林木屋的守护，70KB 60fps 纯矢量呈现。",
      channel: "fairy_tale",
      style: "fairy",
      packId: "pk_fairy_cast",
      beats: [
        { title: "第一幕 · 雪地三滴血", mood: "dawn" as const, action: "idle" as const, subtitle: "冬日窗前，三滴红血落在洁白的雪地上，王后许下心愿。", duration: 3.8, vfx: "none" as const },
        { title: "第二幕 · 森林逃亡", mood: "night" as const, action: "run" as const, subtitle: "猎人不忍心伤害善良的公主，白雪公主独自奔向月夜森林。", duration: 3.8, vfx: "magic_circle" as const },
        { title: "第三幕 · 破晓重逢", mood: "warm" as const, action: "wave" as const, subtitle: "历经三次劫难，白雪公主在晨曦与祝福中迎来新生。", duration: 4.0, vfx: "lens_flare" as const },
      ],
    },
    {
      id: "flm_cyber_samurai_demo",
      title: "霓虹雨夜：猫武士的天台守望",
      summary: "赛博东京雨夜天台，机械猫武士守护妹妹留下的微光灯笼，迎战暗影浪人。",
      channel: "scifi",
      style: "cyber",
      packId: "pk_cyber_cast",
      beats: [
        { title: "第一幕 · 霓虹天台", mood: "cyber" as const, action: "walk" as const, subtitle: "2099 年的暴雨夜，赛博武士提着微光灯笼走上摩天楼顶。", duration: 3.8, vfx: "none" as const },
        { title: "第二幕 · 暗影来袭", mood: "crimson" as const, action: "run" as const, subtitle: "全息警报响起，暗影浪人撕裂雨幕拔刀冲锋！", duration: 3.8, vfx: "magic_circle" as const },
        { title: "第三幕 · 黎明微光", mood: "warm" as const, action: "wave" as const, subtitle: "风暴散去，灯笼的暖光依然照亮整座赛博之城。", duration: 4.0, vfx: "lens_flare" as const },
      ],
    },
    {
      id: "flm_blackhole_explainer",
      title: "3 分钟看懂：掉进黑洞会发生什么？",
      summary: "Kurzgesagt 扁平科普风格纯矢量动画，带你穿越事件视界与时空扭曲。",
      channel: "explainer",
      style: "kurzgesagt",
      packId: "pk_explainer_kit",
      beats: [
        { title: "第一幕 · 事件视界", mood: "night" as const, action: "walk" as const, subtitle: "一旦越过事件视界，连每秒 30 万公里的光也无法逃逸。", duration: 4.0, vfx: "magic_circle" as const },
        { title: "第二幕 · 时间膨胀", mood: "cyber" as const, action: "idle" as const, subtitle: "在外界观察者眼中，你的时间仿佛被引力拉长至静止。", duration: 4.0, vfx: "none" as const },
        { title: "第三幕 · 霍金辐射", mood: "dawn" as const, action: "wave" as const, subtitle: "亿万年后，黑洞也会通过量子效应缓慢蒸发归于星海。", duration: 4.0, vfx: "lens_flare" as const },
      ],
    },
    {
      id: "flm_ink_swordsman",
      title: "水墨江湖 · 孤舟独剑",
      summary: "国风水墨纯矢量意境短片，云海孤亭间一剑破苍穹。",
      channel: "ink_myth",
      style: "ink_wash",
      packId: "pk_ink_myth",
      beats: [
        { title: "第一幕 · 云海独行", mood: "ink" as const, action: "walk" as const, subtitle: "山岚起处，白衣剑客踏云而来，衣袂随清风轻扬。", duration: 3.8, vfx: "none" as const },
        { title: "第二幕 · 剑气如虹", mood: "crimson" as const, action: "dance" as const, subtitle: "一剑出鞘，惊起千重墨浪与漫天飞雪！", duration: 3.8, vfx: "magic_circle" as const },
        { title: "第三幕 · 归隐青山", mood: "warm" as const, action: "wave" as const, subtitle: "尘埃落定，只余青山明月与一声长啸。", duration: 4.0, vfx: "lens_flare" as const },
      ],
    },
  ];

  const now = Math.floor(Date.now() / 1000);
  for (let i = 0; i < starters.length; i++) {
    const st = starters[i];
    const proj = compileBeatsToProject(st.title, st.summary, st.style, st.beats);
    const r2Key = `films/${st.id}/scene.vf.json`;
    await env.ASSETS_BUCKET.put(r2Key, JSON.stringify(proj), {
      httpMetadata: { contentType: "application/json" },
    });
    const dur = Number((proj as { duration: number }).duration || 16);
    const shots = ((proj as { shots: unknown[] }).shots || []).length;
    await env.DB.prepare(
      `INSERT OR IGNORE INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, allow_remix, visibility, views_count, likes_count, remixes_count, created_at, updated_at)
       VALUES (?, 'usr_official', ?, ?, ?, '[]', ?, ?, ?, 1, 'public', ?, ?, ?, ?, ?)`
    )
      .bind(st.id, st.title, st.summary, st.channel, dur, shots, r2Key, 120 + i * 47, 28 + i * 11, 4 + i * 2, now - i * 3600, now)
      .run();
    await env.DB.prepare("INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES (?, ?)")
      .bind(st.id, st.packId)
      .run();
    await env.DB.prepare("INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES (?, 'pk_cinema_vfx')")
      .bind(st.id)
      .run();
  }
}

// Health & Platform info
app.get("/api/health", (c) => {
  return c.json({
    ok: true,
    domain: "tianmadao.com",
    platform: "VectorFilm AI Creator Platform",
    mcp_endpoint: `${getOrigin(c.req.url, c.env.PUBLIC_BASE_URL)}/api/mcp`,
  });
});

// 1. Discover Feed: List Films
app.get("/api/films", async (c) => {
  await ensureStarterFilms(c.env);
  const channel = c.req.query("channel") || "";
  const q = (c.req.query("q") || "").trim().toLowerCase();
  const sort = c.req.query("sort") === "hot" ? "f.likes_count DESC, f.created_at DESC" : "f.created_at DESC";

  const sql = channel && channel !== "all"
    ? `SELECT f.*, u.display_name as author_name, u.handle as author_handle
       FROM films f JOIN users u ON u.id = f.author_id
       WHERE f.visibility = 'public' AND f.channel = ?
       ORDER BY ${sort} LIMIT 40`
    : `SELECT f.*, u.display_name as author_name, u.handle as author_handle
       FROM films f JOIN users u ON u.id = f.author_id
       WHERE f.visibility = 'public'
       ORDER BY ${sort} LIMIT 40`;

  const stmt = channel && channel !== "all" ? c.env.DB.prepare(sql).bind(channel) : c.env.DB.prepare(sql);
  const { results } = await stmt.all<FilmRow>();
  const filtered = (results || []).filter(
    (f) => !q || f.title.toLowerCase().includes(q) || f.summary.toLowerCase().includes(q)
  );
  return c.json({ films: filtered });
});

// 2. Get Single Film Detail + Referenced Packs + Comments
app.get("/api/films/:id", async (c) => {
  await ensureStarterFilms(c.env);
  const id = c.req.param("id");
  const film = await c.env.DB.prepare(
    `SELECT f.*, u.display_name as author_name, u.handle as author_handle
     FROM films f JOIN users u ON u.id = f.author_id
     WHERE f.id = ?`
  )
    .bind(id)
    .first<FilmRow>();
  if (!film) return c.json({ error: "Film not found" }, 404);

  await c.env.DB.prepare("UPDATE films SET views_count = views_count + 1 WHERE id = ?").bind(id).run();

  const { results: packs } = await c.env.DB.prepare(
    `SELECT p.* FROM vfpacks p JOIN film_pack_refs r ON r.pack_id = p.id WHERE r.film_id = ?`
  )
    .bind(id)
    .all<VfPackRow>();

  const { results: comments } = await c.env.DB.prepare(
    `SELECT cm.*, u.display_name as author_name, u.handle as author_handle
     FROM comments cm JOIN users u ON u.id = cm.user_id
     WHERE cm.film_id = ? ORDER BY cm.created_at DESC LIMIT 50`
  )
    .bind(id)
    .all();

  return c.json({ film, packs: packs || [], comments: comments || [] });
});

// 3. Get Pure-Vector Scene JSON from R2
app.get("/api/films/:id/scene", async (c) => {
  await ensureStarterFilms(c.env);
  const id = c.req.param("id");
  const film = await c.env.DB.prepare("SELECT r2_scene_key FROM films WHERE id = ?")
    .bind(id)
    .first<{ r2_scene_key: string }>();
  if (!film) return c.json({ error: "Film not found" }, 404);
  const obj = await c.env.ASSETS_BUCKET.get(film.r2_scene_key);
  if (!obj) return c.json({ error: "Scene payload missing in R2" }, 404);
  return new Response(obj.body, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "public, max-age=300",
    },
  });
});

// 4. Publish Film
app.post("/api/films", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const body = await c.req.json<{
    title: string;
    summary?: string;
    channel?: string;
    project: Record<string, unknown>;
    pack_ids?: string[];
    remix_parent_id?: string;
  }>();
  if (!body.title || !body.project) return c.json({ error: "title and project required" }, 400);

  const filmId = randomToken("flm", 6);
  const r2Key = `films/${filmId}/scene.vf.json`;
  await c.env.ASSETS_BUCKET.put(r2Key, JSON.stringify(body.project), {
    httpMetadata: { contentType: "application/json" },
  });
  const dur = Number((body.project as { duration?: number }).duration || 12);
  const shots = Array.isArray((body.project as { shots?: unknown[] }).shots)
    ? (body.project as { shots: unknown[] }).shots.length
    : 1;
  const now = Math.floor(Date.now() / 1000);
  await c.env.DB.prepare(
    `INSERT INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, remix_parent_id, allow_remix, visibility, created_at, updated_at)
     VALUES (?, ?, ?, ?, ?, '[]', ?, ?, ?, ?, 1, 'public', ?, ?)`
  )
    .bind(
      filmId,
      user.id,
      body.title.trim(),
      (body.summary || "").trim(),
      body.channel || "fairy_tale",
      dur,
      shots,
      r2Key,
      body.remix_parent_id || null,
      now,
      now
    )
    .run();

  if (body.remix_parent_id) {
    await c.env.DB.prepare("UPDATE films SET remixes_count = remixes_count + 1 WHERE id = ?")
      .bind(body.remix_parent_id)
      .run();
  }
  if (Array.isArray(body.pack_ids)) {
    for (const pid of body.pack_ids) {
      await c.env.DB.prepare("INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES (?, ?)")
        .bind(filmId, pid)
        .run();
      await c.env.DB.prepare("UPDATE vfpacks SET uses_count = uses_count + 1 WHERE id = ?")
        .bind(pid)
        .run();
    }
  }
  const base = getOrigin(c.req.url, c.env.PUBLIC_BASE_URL);
  return c.json({ ok: true, id: filmId, watch_url: `${base}/?watch=${filmId}` });
});

// 5. Like & Comment
app.post("/api/films/:id/like", async (c) => {
  const id = c.req.param("id");
  await c.env.DB.prepare("UPDATE films SET likes_count = likes_count + 1 WHERE id = ?").bind(id).run();
  const row = await c.env.DB.prepare("SELECT likes_count FROM films WHERE id = ?")
    .bind(id)
    .first<{ likes_count: number }>();
  return c.json({ ok: true, likes_count: row?.likes_count || 0 });
});

app.post("/api/films/:id/comments", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const id = c.req.param("id");
  const body = await c.req.json<{ content: string; timecode_sec?: number }>();
  if (!body.content?.trim()) return c.json({ error: "content required" }, 400);
  const cid = randomToken("cmt", 6);
  const now = Math.floor(Date.now() / 1000);
  await c.env.DB.prepare(
    "INSERT INTO comments (id, film_id, user_id, timecode_sec, content, created_at) VALUES (?, ?, ?, ?, ?, ?)"
  )
    .bind(cid, id, user.id, body.timecode_sec ?? null, body.content.trim(), now)
    .run();
  return c.json({ ok: true, id: cid });
});

// 6. .vfpack Lego Asset Market
app.get("/api/packs", async (c) => {
  const category = c.req.query("category") || "";
  const q = (c.req.query("q") || "").trim().toLowerCase();
  const { results } = category && category !== "all"
    ? await c.env.DB.prepare("SELECT * FROM vfpacks WHERE category = ? ORDER BY uses_count DESC LIMIT 50")
        .bind(category)
        .all<VfPackRow>()
    : await c.env.DB.prepare("SELECT * FROM vfpacks ORDER BY uses_count DESC LIMIT 50").all<VfPackRow>();
  const filtered = (results || []).filter(
    (p) =>
      !q ||
      p.name.toLowerCase().includes(q) ||
      p.ai_description.toLowerCase().includes(q) ||
      p.ai_keywords_json.toLowerCase().includes(q)
  );
  return c.json({ packs: filtered });
});

// 7. AI Studio: One-Sentence / Short-Story Generation (Workers AI + BYOK) & Conversational Patch
app.post("/api/studio/generate", async (c) => {
  const body = await c.req.json<{ prompt: string; channel?: string }>();
  if (!body.prompt?.trim()) return c.json({ error: "请输入一句话灵感或短文故事" }, 400);
  const byok = readByokHeaders(c.req.raw.headers);
  const result = await generateStoryFilmWithAI(c.env, body.prompt.trim(), body.channel, byok);
  return c.json({ ok: true, ...result });
});

app.post("/api/studio/patch", async (c) => {
  const body = await c.req.json<{ project: Record<string, unknown>; instruction: string }>();
  if (!body.project || !body.instruction?.trim()) {
    return c.json({ error: "project and instruction required" }, 400);
  }
  const patched = patchFilmProjectLocally(body.project, body.instruction.trim());
  return c.json({ ok: true, ...patched });
});

// 8. Local AI Agent Device Flow Authorization (Antigravity / Cursor / Claude Code / CLI)
app.post("/api/auth/device/start", async (c) => {
  const body = await c.req.json<{ scopes?: string; client_name?: string }>().catch(() => ({}));
  const deviceCode = randomToken("dev", 16);
  const userCode = randomUserCode();
  const scopes = (body as { scopes?: string }).scopes || "read,create,publish,packs:write";
  const now = Math.floor(Date.now() / 1000);
  const expiresAt = now + 300;
  await c.env.DB.prepare(
    `INSERT INTO device_auth_codes (device_code, user_code, scopes, status, expires_at, created_at)
     VALUES (?, ?, ?, 'pending', ?, ?)`
  )
    .bind(deviceCode, userCode, scopes, expiresAt, now)
    .run();

  const base = getOrigin(c.req.url, c.env.PUBLIC_BASE_URL);
  return c.json({
    device_code: deviceCode,
    user_code: userCode,
    verification_uri: `${base}/?authorize=${userCode}`,
    expires_in: 300,
    interval: 2,
  });
});

app.post("/api/auth/device/approve", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const body = await c.req.json<{ user_code: string }>();
  const code = (body.user_code || "").trim().toUpperCase();
  const now = Math.floor(Date.now() / 1000);
  const row = await c.env.DB.prepare(
    "SELECT * FROM device_auth_codes WHERE user_code = ? AND status = 'pending' AND expires_at > ?"
  )
    .bind(code, now)
    .first();
  if (!row) return c.json({ error: "授权码无效或已过期" }, 404);

  await c.env.DB.prepare(
    "UPDATE device_auth_codes SET status = 'approved', user_id = ? WHERE user_code = ?"
  )
    .bind(user.id, code)
    .run();
  return c.json({ ok: true, user_code: code, approved_as: user.handle });
});

app.post("/api/auth/device/poll", async (c) => {
  const body = await c.req.json<{ device_code: string; name?: string }>();
  const now = Math.floor(Date.now() / 1000);
  const row = await c.env.DB.prepare("SELECT * FROM device_auth_codes WHERE device_code = ?")
    .bind(body.device_code || "")
    .first<{
      device_code: string;
      user_code: string;
      user_id: string | null;
      scopes: string;
      status: string;
      expires_at: number;
    }>();

  if (!row || row.expires_at <= now) return c.json({ status: "expired" }, 400);
  if (row.status === "pending") return c.json({ status: "pending" });
  if (row.status !== "approved" || !row.user_id) return c.json({ status: row.status }, 400);

  const rawToken = randomToken("vf", 24);
  const tokenHash = await sha256Hex(rawToken);
  const tokenId = randomToken("tok", 6);
  await c.env.DB.prepare(
    `INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at)
     VALUES (?, ?, ?, ?, ?, ?)`
  )
    .bind(tokenId, row.user_id, body.name || "Local AI Agent", tokenHash, row.scopes, now)
    .run();
  await c.env.DB.prepare("UPDATE device_auth_codes SET status = 'consumed' WHERE device_code = ?")
    .bind(row.device_code)
    .run();

  const base = getOrigin(c.req.url, c.env.PUBLIC_BASE_URL);
  return c.json({
    status: "approved",
    access_token: rawToken,
    token_type: "Bearer",
    scopes: row.scopes,
    mcp_endpoint: `${base}/api/mcp`,
  });
});

app.get("/api/auth/tokens", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const { results } = await c.env.DB.prepare(
    "SELECT id, name, scopes, last_used_at, created_at FROM api_tokens WHERE user_id = ? AND revoked_at IS NULL ORDER BY created_at DESC"
  )
    .bind(user.id)
    .all();
  return c.json({ tokens: results || [] });
});

app.delete("/api/auth/tokens/:id", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const now = Math.floor(Date.now() / 1000);
  await c.env.DB.prepare("UPDATE api_tokens SET revoked_at = ? WHERE id = ? AND user_id = ?")
    .bind(now, c.req.param("id"), user.id)
    .run();
  return c.json({ ok: true });
});

// 9. Full-Capability Remote MCP Server (Streamable HTTP JSON-RPC 2.0)
app.post("/api/mcp", async (c) => {
  const body = (await c.req.json()) as Record<string, unknown>;
  const method = String(body.method || "");
  // Allow initialize & tools/list without token for discovery; require valid token for tool execution
  const allowFallback = method === "initialize" || method === "tools/list";
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), allowFallback);
  if (!user) {
    return c.json(
      {
        jsonrpc: "2.0",
        id: body.id ?? null,
        error: {
          code: -32001,
          message: "Unauthorized. Run POST /api/auth/device/start to authorize your local AI agent on tianmadao.com.",
        },
      },
      401
    );
  }
  const byok = readByokHeaders(c.req.raw.headers);
  const base = getOrigin(c.req.url, c.env.PUBLIC_BASE_URL);
  const resp = await handleMcpJsonRpc(c.env, user, body, byok, base);
  return c.json(resp);
});

export default app;
