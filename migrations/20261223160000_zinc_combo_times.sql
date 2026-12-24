-- Move curated times of day and safety rating policy from `zinc_track` to
-- `zinc_combo`, leaving `zinc_track` as pure circuit identity (base track,
-- optional display name, layout, and author).

UPDATE zinc_combo c
SET times = t.times
FROM zinc_track t
WHERE c.zinc_track_id = t.id
  AND c.times IS NULL;

UPDATE zinc_combo
SET times = '[]'::jsonb
WHERE times IS NULL;

UPDATE zinc_combo c
SET safety_mode = t.safety_mode
FROM zinc_track t
WHERE c.zinc_track_id = t.id
  AND c.safety_mode IS NULL;

UPDATE zinc_combo
SET safety_mode = 'standard'
WHERE safety_mode IS NULL;

ALTER TABLE zinc_combo
    ALTER COLUMN times SET DEFAULT '[]'::jsonb,
    ALTER COLUMN times SET NOT NULL,
    ALTER COLUMN safety_mode SET DEFAULT 'standard',
    ALTER COLUMN safety_mode SET NOT NULL;

ALTER TABLE zinc_track
    DROP COLUMN times,
    DROP COLUMN safety_mode;
