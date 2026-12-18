-- VectorFilm Creator Platform D1 Schema (v0.1)

CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY,
  handle TEXT UNIQUE NOT NULL,
  display_name TEXT NOT NULL,
  avatar_url TEXT,
  bio TEXT DEFAULT '',
  role TEXT DEFAULT 'creator',
  credits INTEGER DEFAULT 100,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS films (
  id TEXT PRIMARY KEY,
  author_id TEXT NOT NULL REFERENCES users(id),
  title TEXT NOT NULL,
  summary TEXT DEFAULT '',
  channel TEXT NOT NULL,
  tags_json TEXT DEFAULT '[]',
  duration_sec REAL NOT NULL,
  shot_count INTEGER NOT NULL,
  canvas_w INTEGER DEFAULT 1280,
  canvas_h INTEGER DEFAULT 720,
  r2_scene_key TEXT NOT NULL,
  r2_audio_key TEXT,
  r2_thumb_key TEXT,
  remix_parent_id TEXT REFERENCES films(id),
  allow_remix INTEGER DEFAULT 1,
  visibility TEXT DEFAULT 'public',
  views_count INTEGER DEFAULT 0,
  likes_count INTEGER DEFAULT 0,
  remixes_count INTEGER DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS vfpacks (
  id TEXT PRIMARY KEY,
  author_id TEXT NOT NULL REFERENCES users(id),
  slug TEXT UNIQUE NOT NULL,
  name TEXT NOT NULL,
  category TEXT NOT NULL,
  style_tag TEXT NOT NULL,
  ai_description TEXT DEFAULT '',
  ai_keywords_json TEXT DEFAULT '[]',
  rig_compatible INTEGER DEFAULT 0,
  symbol_count INTEGER NOT NULL,
  r2_pack_key TEXT NOT NULL,
  r2_preview_key TEXT,
  price_credits INTEGER DEFAULT 0,
  uses_count INTEGER DEFAULT 0,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS film_pack_refs (
  film_id TEXT NOT NULL REFERENCES films(id) ON DELETE CASCADE,
  pack_id TEXT NOT NULL REFERENCES vfpacks(id),
  PRIMARY KEY (film_id, pack_id)
);

CREATE TABLE IF NOT EXISTS film_likes (
  user_id TEXT NOT NULL REFERENCES users(id),
  film_id TEXT NOT NULL REFERENCES films(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (user_id, film_id)
);

CREATE TABLE IF NOT EXISTS comments (
  id TEXT PRIMARY KEY,
  film_id TEXT NOT NULL REFERENCES films(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id),
  timecode_sec REAL,
  content TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS device_auth_codes (
  device_code TEXT PRIMARY KEY,
  user_code TEXT UNIQUE NOT NULL,
  user_id TEXT REFERENCES users(id),
  scopes TEXT DEFAULT 'read,create,publish,packs:write',
  status TEXT DEFAULT 'pending',
  expires_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS api_tokens (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  token_hash TEXT UNIQUE NOT NULL,
  scopes TEXT NOT NULL,
  last_used_at INTEGER,
  revoked_at INTEGER,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_films_channel_created ON films(channel, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_films_author ON films(author_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_vfpacks_category_uses ON vfpacks(category, uses_count DESC);

-- Seed official creator account & starter .vfpack Lego catalog
INSERT OR IGNORE INTO users (id, handle, display_name, bio, role, credits, created_at)
VALUES ('usr_official', 'vectorfilm', 'VectorFilm 官方工坊', '纯矢量 60fps 动画引擎与开源积木库', 'admin', 99999, 1734500000);

INSERT OR IGNORE INTO vfpacks (id, author_id, slug, name, category, style_tag, ai_description, ai_keywords_json, rig_compatible, symbol_count, r2_pack_key, price_credits, uses_count, created_at)
VALUES
  ('pk_fairy_cast', 'usr_official', 'fairy-12bone-cast', '童话 12 骨骼角色包（公主/王后/王子/猎人/小矮人）', 'character_rig', 'fairy', 'Cel-shaded 12-bone articulated fairy tale characters with walking, running, waving, dancing and fainting animations.', '["童话","白雪公主","公主","王后","王子","猎人","小矮人","森林","魔法"]', 1, 13, 'builtin:fairy_cast', 0, 128, 1734500000),
  ('pk_cyber_cast', 'usr_official', 'cyberpunk-samurai-cast', '赛博霓虹角色包（猫武士/暗影浪人/全息无人机）', 'character_rig', 'cyber', 'Neon cyberpunk articulated samurai and ronin characters for rain-slicked rooftops, rooftop duels, and sci-fi stories.', '["赛博","科幻","霓虹","猫武士","浪人","雨夜","天台","未来","机器人"]', 1, 8, 'builtin:cyber_cast', 0, 96, 1734500000),
  ('pk_explainer_kit', 'usr_official', 'kurzgesagt-explainer-kit', '扁平科普解说包（宇航员/行星/大脑/数据图表）', 'character_rig', 'kurzgesagt', 'Clean Kurzgesagt-style flat vector explainer characters, planets, rockets, neurons, and animated diagrams for educational videos.', '["科普","宇宙","黑洞","科学","地球","火箭","AI","历史","知识","解释"]', 1, 10, 'builtin:explainer_kit', 0, 142, 1734500000),
  ('pk_ink_myth', 'usr_official', 'ink-wash-myth-pack', '国风水墨仙侠包（剑客/仙鹤/云海/古亭）', 'background_set', 'ink_wash', 'Chinese ink-wash painting style mountains, pagodas, cranes, and martial arts heroes for wuxia and mythology stories.', '["国风","水墨","仙侠","武侠","古风","剑客","山水","神话","江湖"]', 1, 9, 'builtin:ink_myth', 0, 84, 1734500000),
  ('pk_cinema_vfx', 'usr_official', 'cinema-vfx-pack', '电影级纯矢量特效包（魔法阵/火焰/速度线/镜头光晕）', 'vfx', 'universal', 'Pure-vector animated magic circles, fire flames, anime speed lines, lens flares, and cinema title plates.', '["特效","魔法阵","火焰","速度线","光晕","片头","战斗","爆炸"]', 0, 5, 'builtin:cinema_vfx', 0, 310, 1734500000);
