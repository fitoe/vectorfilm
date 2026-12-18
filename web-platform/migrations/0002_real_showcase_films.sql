-- Replace placeholder starter films with real VectorFilm engine works stored in R2
DELETE FROM film_pack_refs WHERE film_id IN ('flm_snow_white_demo', 'flm_cyber_samurai_demo', 'flm_blackhole_explainer', 'flm_ink_swordsman');
DELETE FROM comments WHERE film_id IN ('flm_snow_white_demo', 'flm_cyber_samurai_demo', 'flm_blackhole_explainer', 'flm_ink_swordsman');
DELETE FROM films WHERE id IN ('flm_snow_white_demo', 'flm_cyber_samurai_demo', 'flm_blackhole_explainer', 'flm_ink_swordsman');

INSERT OR REPLACE INTO films (
  id, author_id, title, summary, channel, tags_json, duration_sec, shot_count,
  r2_scene_key, allow_remix, visibility, views_count, likes_count, remixes_count, created_at, updated_at
) VALUES
(
  'flm_snow_white_complete', 'usr_official',
  '白雪公主与七个小矮人（17 镜头完整版）',
  '从冬日窗前雪地三滴血的许愿、魔镜对答、逃入森林木屋、三次毒害劫难，到玻璃棺苏醒与婚礼结局。17 个连续镜头、27 个独立矢量元件全程实时渲染。',
  'fairy_tale', '["童话","长片","17镜头","纯矢量"]', 72.8, 17,
  'films/flm_snow_white_complete/scene.vf.json', 1, 'public', 342, 86, 12,
  strftime('%s','now') - 300, strftime('%s','now')
),
(
  'flm_cyber_lantern', 'usr_official',
  '雨夜中的微光灯笼',
  '六幕纯矢量雨夜武士短片：雨夜守望、暗影逼近、受挫坠灯、静默抉择、雷鸣挥剑逆转与破晓重逢，包含雨丝天气、体积光束与口型驱动。',
  'scifi', '["赛博","雨夜","武士","6幕"]', 21.4, 6,
  'films/flm_cyber_lantern/scene.vf.json', 1, 'public', 218, 64, 9,
  strftime('%s','now') - 1800, strftime('%s','now')
),
(
  'flm_morph_poem', 'usr_official',
  '露珠 · 莲花 · 灵鸟 · 星芒',
  '纯矢量贝塞尔形状补间与挤压拉伸形变实验：单一路径在露珠、莲花、展翅灵鸟与星芒之间平滑流体变形。',
  'experimental', '["形状补间","贝塞尔","变形"]', 8.0, 1,
  'films/flm_morph_poem/scene.vf.json', 1, 'public', 175, 51, 7,
  strftime('%s','now') - 3600, strftime('%s','now')
),
(
  'flm_dwarfs_cottage', 'usr_official',
  '森林木屋与七个小矮人',
  '纯矢量角色元件与路径跟随演示：月夜松林中的森林木屋、风吹树冠形变与列队归来的小矮人元件实例。',
  'fairy_tale', '["元件实例","路径跟随","森林木屋"]', 8.0, 1,
  'films/flm_dwarfs_cottage/scene.vf.json', 1, 'public', 149, 43, 5,
  strftime('%s','now') - 5400, strftime('%s','now')
),
(
  'flm_25d_stage', 'usr_official',
  '2.5D 透视舞台与空间景深',
  '矢量舞台 2.5D 摄像机推拉、Z 轴景深视差、剪裁遮罩与元件嵌套渲染演示。',
  'experimental', '["2.5D","透视镜头","遮罩"]', 6.0, 1,
  'films/flm_25d_stage/scene.vf.json', 1, 'public', 128, 39, 4,
  strftime('%s','now') - 7200, strftime('%s','now')
);

INSERT OR IGNORE INTO film_pack_refs (film_id, pack_id) VALUES
('flm_snow_white_complete', 'pk_fairy_cast'),
('flm_snow_white_complete', 'pk_cinema_vfx'),
('flm_cyber_lantern', 'pk_cyber_cast'),
('flm_cyber_lantern', 'pk_cinema_vfx'),
('flm_morph_poem', 'pk_cinema_vfx'),
('flm_dwarfs_cottage', 'pk_fairy_cast'),
('flm_25d_stage', 'pk_fairy_cast');
