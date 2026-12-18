export interface Env {
  DB: D1Database;
  ASSETS_BUCKET: R2Bucket;
  AI?: Ai;
  ASSETS?: Fetcher;
}

export interface ByokConfig {
  baseUrl?: string;
  apiKey?: string;
  model?: string;
}

export interface AuthUser {
  id: string;
  handle: string;
  display_name: string;
  role: string;
  credits: number;
  scopes: string[];
}

export interface VfPackRow {
  id: string;
  author_id: string;
  slug: string;
  name: string;
  category: string;
  style_tag: string;
  ai_description: string;
  ai_keywords_json: string;
  rig_compatible: number;
  symbol_count: number;
  r2_pack_key: string;
  price_credits: number;
  uses_count: number;
  created_at: number;
}

export interface FilmRow {
  id: string;
  author_id: string;
  title: string;
  summary: string;
  channel: string;
  tags_json: string;
  duration_sec: number;
  shot_count: number;
  canvas_w: number;
  canvas_h: number;
  r2_scene_key: string;
  r2_audio_key: string | null;
  r2_thumb_key: string | null;
  remix_parent_id: string | null;
  allow_remix: number;
  visibility: string;
  views_count: number;
  likes_count: number;
  remixes_count: number;
  created_at: number;
  updated_at: number;
  author_name?: string;
  author_handle?: string;
}
