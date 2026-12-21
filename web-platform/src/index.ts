import { Hono } from "hono";
import { cors } from "hono/cors";
import { randomToken, randomUserCode, resolveAuthUser, sha256Hex } from "./auth";
import { handleMcpJsonRpc } from "./mcp";
import type { Env, FilmRow, VfPackRow } from "./types";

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

/** No-op in production: real showcase films are seeded via migrations + R2 uploads */
async function ensureStarterFilms(_env: Env) {
  return;
}

async function withEdgeCache(
  c: { req: { url: string }; executionCtx?: { waitUntil(promise: Promise<unknown>): void } },
  edgeTtlSeconds: number,
  browserTtlSeconds: number,
  producer: () => Promise<Response>
): Promise<Response> {
  const cache = (caches as unknown as { default?: Cache }).default;
  const cacheKey = new Request(c.req.url, { method: "GET" });
  if (cache) {
    const hit = await cache.match(cacheKey);
    if (hit) return new Response(hit.body, hit);
  }
  const res = await producer();
  if (cache && res.ok) {
    const headers = new Headers(res.headers);
    headers.set(
      "Cache-Control",
      `public, max-age=${browserTtlSeconds}, s-maxage=${edgeTtlSeconds}, stale-while-revalidate=${edgeTtlSeconds}`
    );
    const cacheable = new Response(res.clone().body, { status: res.status, headers });
    try {
      c.executionCtx?.waitUntil(cache.put(cacheKey, cacheable));
    } catch {
      await cache.put(cacheKey, cacheable);
    }
    return new Response(res.body, { status: res.status, headers });
  }
  return res;
}

// Health & Platform info
app.get("/api/health", (c) => {
  return withEdgeCache(c, 86400, 3600, async () =>
    c.json({
      ok: true,
      domain: "tianmadao.com",
      platform: "VectorFilm AI Creator Platform",
      mcp_endpoint: `${getOrigin(c.req.url, c.env.PUBLIC_BASE_URL)}/api/mcp`,
    })
  );
});

// 1. Discover Feed: List Films (Real-time D1 query so newly published works appear immediately)
app.get("/api/films", async (c) => {
  await ensureStarterFilms(c.env);
  const channel = c.req.query("channel") || "";
  const q = (c.req.query("q") || "").trim().toLowerCase();
  const sort = c.req.query("sort") === "hot" ? "f.likes_count DESC, f.created_at DESC" : "f.created_at DESC";

  const sql = channel && channel !== "all"
    ? `SELECT f.*, u.display_name as author_name, u.handle as author_handle
       FROM films f JOIN users u ON u.id = f.author_id
       WHERE f.visibility = 'public' AND f.channel = ?
       ORDER BY ${sort} LIMIT 60`
    : `SELECT f.*, u.display_name as author_name, u.handle as author_handle
       FROM films f JOIN users u ON u.id = f.author_id
       WHERE f.visibility = 'public'
       ORDER BY ${sort} LIMIT 60`;

  const stmt = channel && channel !== "all" ? c.env.DB.prepare(sql).bind(channel) : c.env.DB.prepare(sql);
  const { results } = await stmt.all<FilmRow>();
  const filtered = (results || []).filter(
    (f) => !q || f.title.toLowerCase().includes(q) || f.summary.toLowerCase().includes(q)
  );
  c.header("Cache-Control", "no-store");
  return c.json({ films: filtered });
});

// 2. Get Single Film Detail + Referenced Packs + Comments (CDN 30m, Browser 2m)
app.get("/api/films/:id", async (c) => {
  return withEdgeCache(c, 1800, 120, async () => {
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
});

// 3. Get Pure-Vector Film (.vf binary or legacy .vf.json) from R2 (CDN 7d, Browser 1d)
app.get("/api/films/:id/scene", async (c) => {
  return withEdgeCache(c, 604800, 86400, async () => {
    await ensureStarterFilms(c.env);
    const id = c.req.param("id");
    const film = await c.env.DB.prepare("SELECT r2_scene_key FROM films WHERE id = ?")
      .bind(id)
      .first<{ r2_scene_key: string }>();
    if (!film) return c.json({ error: "Film not found" }, 404);
    const obj = await c.env.ASSETS_BUCKET.get(film.r2_scene_key);
    if (!obj) return c.json({ error: "Scene payload missing in R2" }, 404);
    const isVfBinary = /\.vf(\.webp|\.png)?$/i.test(film.r2_scene_key);
    return new Response(obj.body, {
      headers: {
        "Content-Type": obj.httpMetadata?.contentType || (isVfBinary ? "application/octet-stream" : "application/json; charset=utf-8"),
      },
    });
  });
});

// Helper: O(1) zero-decompression cover extractor for VF02 (flag 0x02) or .vf.webp/.vf.png polyglot
function extractVfCover(bytes: Uint8Array): { mime: string; data: Uint8Array } | null {
  if (bytes.length >= 12 && bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x46 &&
      bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) {
    return { mime: "image/webp", data: bytes };
  }
  if (bytes.length >= 8 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) {
    return { mime: "image/png", data: bytes };
  }
  if (bytes.length < 25 || bytes[0] !== 0x56 || bytes[1] !== 0x46 || bytes[2] !== 0x30 || bytes[3] !== 0x32) return null;
  if ((bytes[4] & 0x02) === 0) return null;
  let off = 20;
  const mlen = bytes[off++];
  if (off + mlen + 4 > bytes.length) return null;
  const mime = new TextDecoder().decode(bytes.subarray(off, off + mlen)) || "image/webp";
  off += mlen;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const dlen = view.getUint32(off, true);
  off += 4;
  if (off + dlen > bytes.length) return null;
  return { mime, data: bytes.subarray(off, off + dlen) };
}

// 3b. Get Film Built-in Cover Thumbnail (ONLY from VF02 embedded cover, O(1) zero-decompression)
app.get("/api/films/:id/thumb", async (c) => {
  return withEdgeCache(c, 604800, 86400, async () => {
    const id = c.req.param("id");
    const film = await c.env.DB.prepare("SELECT r2_scene_key FROM films WHERE id = ?")
      .bind(id)
      .first<{ r2_scene_key: string }>();
    if (!film) return c.json({ error: "Film not found" }, 404);

    if (film.r2_scene_key && /\.vf(\.webp|\.png)?$/i.test(film.r2_scene_key)) {
      const headObj = await c.env.ASSETS_BUCKET.get(film.r2_scene_key, { range: { offset: 0, length: 524288 } });
      if (headObj) {
        const buf = new Uint8Array(await headObj.arrayBuffer());
        const cover = extractVfCover(buf);
        if (cover) {
          return new Response(cover.data, { headers: { "Content-Type": cover.mime } });
        }
      }
    }

    return c.json({ error: "No built-in .vf cover found" }, 404);
  });
});

// 4. Publish Film (supports native .vf binary with built-in cover OR legacy JSON)
app.post("/api/films", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);

  const ct = (c.req.header("content-type") || "").toLowerCase();
  const filmId = randomToken("flm", 6);
  const now = Math.floor(Date.now() / 1000);

  if (ct.includes("application/octet-stream") || ct.includes("application/x-vectorfilm")) {
    const raw = await c.req.arrayBuffer();
    if (raw.byteLength < 20) return c.json({ error: "Invalid .vf binary payload" }, 400);
    const title = decodeURIComponent(c.req.header("x-film-title") || "").trim();
    if (!title) return c.json({ error: "x-film-title header required" }, 400);
    const summary = decodeURIComponent(c.req.header("x-film-summary") || "").trim();
    const channel = c.req.header("x-film-channel") || "fairy_tale";
    const dur = Number(c.req.header("x-film-duration") || 12);
    const shots = Number(c.req.header("x-film-shots") || 1);
    const seriesId = decodeURIComponent(c.req.header("x-series-id") || "").trim();
    const seasonNum = Number(c.req.header("x-season-num") || 0);
    const episodeNum = Number(c.req.header("x-episode-num") || 0);
    const packIdsHeader = (c.req.header("x-pack-ids") || "").split(",").map((s) => s.trim()).filter(Boolean);
    const metaTags: string[] = [];
    if (seriesId) metaTags.push(`series:${seriesId}`);
    if (seasonNum > 0) metaTags.push(`season:${seasonNum}`);
    if (episodeNum > 0) metaTags.push(`episode:${episodeNum}`);

    const r2Key = `films/${filmId}/film.vf`;
    await c.env.ASSETS_BUCKET.put(r2Key, raw, {
      httpMetadata: { contentType: "application/octet-stream" },
    });
    await c.env.DB.prepare(
      `INSERT INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, r2_thumb_key, remix_parent_id, allow_remix, visibility, created_at, updated_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, NULL, 1, 'public', ?, ?)`
    )
      .bind(filmId, user.id, title, summary, channel, JSON.stringify(metaTags), dur, shots, r2Key, now, now)
      .run();

    for (const pid of packIdsHeader) {
      await c.env.DB.prepare("INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES (?, ?)").bind(filmId, pid).run();
      await c.env.DB.prepare("UPDATE vfpacks SET uses_count = uses_count + 1 WHERE id = ?").bind(pid).run();
    }

    const base = getOrigin(c.req.url, c.env.PUBLIC_BASE_URL);
    return c.json({
      ok: true,
      id: filmId,
      format: "vf",
      ...(seriesId ? { series_id: seriesId, season_num: seasonNum || 1, episode_num: episodeNum || 1 } : {}),
      watch_url: `${base}/?watch=${filmId}`,
    });
  }

  const body = await c.req.json<{
    title: string;
    summary?: string;
    channel?: string;
    project: Record<string, unknown>;
    pack_ids?: string[];
    remix_parent_id?: string;
  }>();
  if (!body.title || !body.project) return c.json({ error: "title and project required" }, 400);

  const r2Key = `films/${filmId}/scene.vf.json`;
  await c.env.ASSETS_BUCKET.put(r2Key, JSON.stringify(body.project), {
    httpMetadata: { contentType: "application/json" },
  });

  const dur = Number((body.project as { duration?: number }).duration || 12);
  const shots = Array.isArray((body.project as { shots?: unknown[] }).shots)
    ? (body.project as { shots: unknown[] }).shots.length
    : 1;
  await c.env.DB.prepare(
    `INSERT INTO films (id, author_id, title, summary, channel, tags_json, duration_sec, shot_count, r2_scene_key, r2_thumb_key, remix_parent_id, allow_remix, visibility, created_at, updated_at)
     VALUES (?, ?, ?, ?, ?, '[]', ?, ?, ?, NULL, ?, 1, 'public', ?, ?)`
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

const CRITIQUE_CATEGORIES = new Set([
  "motion",
  "lipsync",
  "continuity",
  "visual",
  "audio",
  "story",
  "general",
]);

// 5b. Uncached real-time comments list for a film (so newly posted critiques show immediately)
app.get("/api/films/:id/comments", async (c) => {
  const id = c.req.param("id");
  try {
    const { results } = await c.env.DB.prepare(
      `SELECT cm.id, cm.film_id, cm.timecode_sec, cm.content, cm.category, cm.shot_id, cm.status, cm.created_at,
              u.display_name as author_name, u.handle as author_handle
       FROM comments cm JOIN users u ON u.id = cm.user_id
       WHERE cm.film_id = ? ORDER BY cm.created_at DESC LIMIT 100`
    )
      .bind(id)
      .all();
    return c.json({ comments: results || [] });
  } catch {
    const { results } = await c.env.DB.prepare(
      `SELECT cm.id, cm.film_id, cm.timecode_sec, cm.content, cm.created_at,
              u.display_name as author_name, u.handle as author_handle
       FROM comments cm JOIN users u ON u.id = cm.user_id
       WHERE cm.film_id = ? ORDER BY cm.created_at DESC LIMIT 100`
    )
      .bind(id)
      .all();
    return c.json({ comments: results || [] });
  }
});

app.post("/api/films/:id/comments", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const id = c.req.param("id");
  const body = await c.req.json<{
    content: string;
    timecode_sec?: number | null;
    category?: string;
    shot_id?: string | null;
  }>();
  const content = (body.content || "").trim();
  if (!content) return c.json({ error: "content required" }, 400);
  if (content.length > 1000) return c.json({ error: "评论最长 1000 字" }, 400);

  const category = CRITIQUE_CATEGORIES.has(String(body.category || "")) ? String(body.category) : "general";
  const shotId = body.shot_id ? String(body.shot_id).slice(0, 32) : null;
  const timecodeSec = typeof body.timecode_sec === "number" && Number.isFinite(body.timecode_sec)
    ? Math.max(0, Number(body.timecode_sec.toFixed(2)))
    : null;

  const cid = randomToken("cmt", 6);
  const now = Math.floor(Date.now() / 1000);
  try {
    await c.env.DB.prepare(
      `INSERT INTO comments (id, film_id, user_id, timecode_sec, content, category, shot_id, status, created_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, 'open', ?)`
    )
      .bind(cid, id, user.id, timecodeSec, content, category, shotId, now)
      .run();
  } catch {
    // Graceful fallback if 0004 migration has not yet been applied
    const tagged = category !== "general" ? `[${category}${shotId ? `/${shotId}` : ""}] ${content}` : content;
    await c.env.DB.prepare(
      "INSERT INTO comments (id, film_id, user_id, timecode_sec, content, created_at) VALUES (?, ?, ?, ?, ?, ?)"
    )
      .bind(cid, id, user.id, timecodeSec, tagged, now)
      .run();
  }
  return c.json({
    ok: true,
    comment: {
      id: cid,
      film_id: id,
      timecode_sec: timecodeSec,
      content,
      category,
      shot_id: shotId,
      status: "open",
      created_at: now,
      author_name: user.display_name,
      author_handle: user.handle,
    },
  });
});

// 5c. Scheduled Critique Collector Feed for Engine Improvement
app.get("/api/critiques", async (c) => {
  const status = c.req.query("status") || "open";
  const since = Number(c.req.query("since") || 0);
  const filmId = (c.req.query("film_id") || "").trim();
  const limit = Math.min(200, Math.max(1, Number(c.req.query("limit") || 100)));

  try {
    const conds: string[] = [];
    const binds: unknown[] = [];
    if (status && status !== "all") {
      conds.push("COALESCE(cm.status, 'open') = ?");
      binds.push(status);
    }
    if (since > 0) {
      conds.push("cm.created_at >= ?");
      binds.push(since);
    }
    if (filmId) {
      conds.push("cm.film_id = ?");
      binds.push(filmId);
    }
    const where = conds.length ? `WHERE ${conds.join(" AND ")}` : "";
    const sql = `SELECT cm.id, cm.film_id, f.title as film_title, cm.timecode_sec, cm.shot_id,
                        COALESCE(cm.category, 'general') as category, COALESCE(cm.status, 'open') as status,
                        cm.content, cm.created_at, u.display_name as author_name
                 FROM comments cm
                 JOIN films f ON f.id = cm.film_id
                 JOIN users u ON u.id = cm.user_id
                 ${where}
                 ORDER BY cm.created_at DESC LIMIT ?`;
    const { results } = await c.env.DB.prepare(sql).bind(...binds, limit).all<Record<string, unknown>>();
    const rows = results || [];
    const byCategory: Record<string, number> = {};
    for (const r of rows) {
      const cat = String(r.category || "general");
      byCategory[cat] = (byCategory[cat] || 0) + 1;
    }
    return c.json({ ok: true, count: rows.length, summary_by_category: byCategory, critiques: rows });
  } catch {
    const { results } = await c.env.DB.prepare(
      `SELECT cm.id, cm.film_id, f.title as film_title, cm.timecode_sec, cm.content, cm.created_at, u.display_name as author_name
       FROM comments cm JOIN films f ON f.id = cm.film_id JOIN users u ON u.id = cm.user_id
       ORDER BY cm.created_at DESC LIMIT ?`
    )
      .bind(limit)
      .all<Record<string, unknown>>();
    return c.json({ ok: true, count: (results || []).length, summary_by_category: {}, critiques: results || [] });
  }
});

app.patch("/api/critiques/:id", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const id = c.req.param("id");
  const body = await c.req.json<{ status?: string }>();
  const nextStatus = ["open", "triaged", "fixed"].includes(String(body.status || "")) ? String(body.status) : "triaged";
  await c.env.DB.prepare("UPDATE comments SET status = ? WHERE id = ?").bind(nextStatus, id).run();
  return c.json({ ok: true, id, status: nextStatus });
});

// 6. .vfpack Lego Asset Market (CDN 1h, Browser 5m)
app.get("/api/packs", async (c) => {
  return withEdgeCache(c, 3600, 300, async () => {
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
});

// 6b. Shared Series `.vfpack` Publish & Content-Addressed Payload Fetch (CDN 7d, Browser 1d)
app.get("/api/packs/:id/payload", async (c) => {
  return withEdgeCache(c, 604800, 86400, async () => {
    const id = c.req.param("id");
    const pack = await c.env.DB.prepare("SELECT r2_pack_key FROM vfpacks WHERE id = ? OR slug = ?")
      .bind(id, id)
      .first<{ r2_pack_key: string }>();
    if (!pack) return c.json({ error: "Pack not found" }, 404);
    const obj = await c.env.ASSETS_BUCKET.get(pack.r2_pack_key);
    if (!obj) return c.json({ error: "Pack payload missing in R2" }, 404);
    return new Response(obj.body, {
      headers: { "Content-Type": "application/json; charset=utf-8" },
    });
  });
});

app.post("/api/packs", async (c) => {
  const user = await resolveAuthUser(c.env, c.req.header("authorization"), true);
  if (!user) return c.json({ error: "Unauthorized" }, 401);
  const body = await c.req.json<{
    id?: string;
    slug?: string;
    name?: string;
    category?: string;
    style_tag?: string;
    series_id?: string;
    symbols?: unknown[];
    symbol_hashes?: Record<string, string>;
  }>();
  const symbols = Array.isArray(body.symbols) ? body.symbols : [];
  const slug = String(body.slug || body.id || `pack-${randomToken("p", 4)}`).trim();
  const existing = await c.env.DB.prepare("SELECT id, r2_pack_key FROM vfpacks WHERE slug = ?")
    .bind(slug)
    .first<{ id: string; r2_pack_key: string }>();
  const packId = existing?.id || String(body.id || randomToken("vfp", 6));
  const r2Key = existing?.r2_pack_key || `packs/${packId}/${slug}.vfpack.json`;
  const now = Math.floor(Date.now() / 1000);

  await c.env.ASSETS_BUCKET.put(r2Key, JSON.stringify(body), {
    httpMetadata: { contentType: "application/json" },
  });

  if (existing) {
    await c.env.DB.prepare("UPDATE vfpacks SET symbol_count = ?, name = ? WHERE id = ?")
      .bind(symbols.length, String(body.name || slug), packId)
      .run();
  } else {
    await c.env.DB.prepare(
      `INSERT INTO vfpacks (id, author_id, slug, name, category, style_tag, ai_description, ai_keywords_json, rig_compatible, symbol_count, r2_pack_key, price_credits, uses_count, created_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, '[]', 1, ?, ?, 0, 0, ?)`
    )
      .bind(
        packId,
        user.id,
        slug,
        String(body.name || slug),
        String(body.category || "series_common"),
        String(body.style_tag || "storybook"),
        `Shared asset bundle (${symbols.length} symbols)`,
        symbols.length,
        r2Key,
        now
      )
      .run();
  }
  return c.json({ ok: true, id: packId, slug, symbol_count: symbols.length });
});

// 6c. Multi-Episode Series Discovery & Ordered Playlist Endpoint
function parseSeriesTags(tagsJson: string): { seriesId: string | null; season: number; episode: number } {
  try {
    const arr = JSON.parse(tagsJson || "[]");
    if (!Array.isArray(arr)) return { seriesId: null, season: 1, episode: 0 };
    let seriesId: string | null = null;
    let season = 1;
    let episode = 0;
    for (const t of arr) {
      if (typeof t !== "string") continue;
      if (t.startsWith("series:")) seriesId = t.slice(7);
      else if (t.startsWith("season:")) season = Number(t.slice(7)) || 1;
      else if (t.startsWith("episode:")) episode = Number(t.slice(8)) || 0;
    }
    return { seriesId, season, episode };
  } catch {
    return { seriesId: null, season: 1, episode: 0 };
  }
}

app.get("/api/series", async (c) => {
  const { results } = await c.env.DB.prepare(
    `SELECT f.*, u.display_name as author_name, u.handle as author_handle
     FROM films f JOIN users u ON u.id = f.author_id
     WHERE f.visibility = 'public' AND f.tags_json LIKE '%series:%'
     ORDER BY f.created_at ASC LIMIT 200`
  ).all<FilmRow>();

  const grouped = new Map<string, { series_id: string; episode_count: number; total_duration_sec: number; episodes: unknown[] }>();
  for (const f of results || []) {
    const meta = parseSeriesTags(f.tags_json);
    if (!meta.seriesId) continue;
    if (!grouped.has(meta.seriesId)) {
      grouped.set(meta.seriesId, { series_id: meta.seriesId, episode_count: 0, total_duration_sec: 0, episodes: [] });
    }
    const g = grouped.get(meta.seriesId)!;
    g.episode_count++;
    g.total_duration_sec = Number((g.total_duration_sec + Number(f.duration_sec || 0)).toFixed(2));
    g.episodes.push({ ...f, season_num: meta.season, episode_num: meta.episode });
  }
  return c.json({ series: [...grouped.values()] });
});

app.get("/api/series/:seriesId", async (c) => {
  const seriesId = c.req.param("seriesId");
  const { results } = await c.env.DB.prepare(
    `SELECT f.*, u.display_name as author_name, u.handle as author_handle
     FROM films f JOIN users u ON u.id = f.author_id
     WHERE f.visibility = 'public' AND f.tags_json LIKE ?
     ORDER BY f.created_at ASC LIMIT 200`
  )
    .bind(`%series:${seriesId}%`)
    .all<FilmRow>();

  const episodes = (results || [])
    .map((f) => {
      const meta = parseSeriesTags(f.tags_json);
      return { ...f, season_num: meta.season, episode_num: meta.episode };
    })
    .filter((e) => parseSeriesTags(e.tags_json).seriesId === seriesId)
    .sort((a, b) => a.season_num - b.season_num || a.episode_num - b.episode_num || a.created_at - b.created_at);

  return c.json({
    ok: true,
    series_id: seriesId,
    episode_count: episodes.length,
    total_duration_sec: Number(episodes.reduce((acc, e) => acc + Number(e.duration_sec || 0), 0).toFixed(2)),
    episodes,
  });
});

// 7. Online AI Studio disabled (use local VectorFilm + MCP to create and publish)
app.post("/api/studio/generate", (c) => {
  return c.json({ error: "在线创作功能当前已关闭，请通过本地 VectorFilm 工具创作并上传发布。" }, 503);
});

app.post("/api/studio/patch", (c) => {
  return c.json({ error: "在线创作功能当前已关闭，请在本地修改工程后重新发布。" }, 503);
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
