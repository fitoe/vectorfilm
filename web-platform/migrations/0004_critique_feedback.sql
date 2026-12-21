-- Upgrade comments table to support structured user critiques for engine improvement
ALTER TABLE comments ADD COLUMN category TEXT DEFAULT 'general';
ALTER TABLE comments ADD COLUMN shot_id TEXT;
ALTER TABLE comments ADD COLUMN status TEXT DEFAULT 'open';

CREATE INDEX IF NOT EXISTS idx_comments_status_created ON comments(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_comments_film_created ON comments(film_id, created_at DESC);
