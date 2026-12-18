-- Add Cinema-Grade Pure-Vector Snow White V2 Showcase as the featured top film
INSERT OR REPLACE INTO films (
  id, author_id, title, summary, channel, tags_json, duration_sec, shot_count,
  r2_scene_key, allow_remix, visibility, views_count, likes_count, remixes_count, created_at, updated_at
) VALUES (
  'flm_snow_white_cinema_v2', 'usr_official',
  '白雪公主 · 雪地三滴血与魔镜（插画级纯矢量重制）',
  '采用新版赛璐珞纯矢量美术规范重制：哥特菱格雪窗与三滴红血、嵌套遮罩翡翠魔镜大殿、以及 35+ 矢量图层精绘的眨眼白雪公主与林间知更鸟特写，宽银幕 60fps 实时渲染。',
  'fairy_tale', '["插画级","赛璐珞","重制标杆","纯矢量"]', 18.5, 3,
  'films/flm_snow_white_cinema_v2/scene.vf.json', 1, 'public', 512, 128, 19,
  strftime('%s','now'), strftime('%s','now')
);

INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES
('flm_snow_white_cinema_v2', 'pk_fairy_cast'),
('flm_snow_white_cinema_v2', 'pk_cinema_vfx');
