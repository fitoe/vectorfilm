-- Add Cinema-Grade Pure-Vector Snow White V2 Showcase as the featured top film
INSERT OR REPLACE INTO films (
  id, author_id, title, summary, channel, tags_json, duration_sec, shot_count,
  r2_scene_key, allow_remix, visibility, views_count, likes_count, remixes_count, created_at, updated_at
) VALUES (
  'flm_snow_white_cinema_v2', 'usr_official',
  '白雪公主 · 雪地三滴血与魔镜（8 镜头电影声画版）',
  '商业级纯矢量 8 镜头剪辑与完整声画体验：胶片颗粒 + 柔和泛光 + 手绘描边、针尖三滴血极特写、王后问镜口型与嫉妒变脸表演、翡翠魔镜反打与晨光森林知更鸟特写，内置同步配乐与拟音。',
  'fairy_tale', '["8镜头","电影配乐","赛璐珞","纯矢量"]', 26.0, 8,
  'films/flm_snow_white_cinema_v2/scene.vf.json', 1, 'public', 512, 128, 19,
  strftime('%s','now'), strftime('%s','now')
);

INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES
('flm_snow_white_cinema_v2', 'pk_fairy_cast'),
('flm_snow_white_cinema_v2', 'pk_cinema_vfx');
