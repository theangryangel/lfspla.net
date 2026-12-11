-- Event occurrences use generated numeric IDs, independently of their title.
-- Preserve existing rows and selection while moving the initial text IDs away.
ALTER TABLE zinc_event ADD COLUMN numeric_id BIGSERIAL;
ALTER TABLE zinc_event ADD COLUMN demo_key TEXT;
UPDATE zinc_event
SET demo_key = regexp_replace(id, '^demo-[0-9a-f]{16}-', '')
WHERE id ~ '^demo-[0-9a-f]{16}-';
ALTER TABLE zinc_event DROP CONSTRAINT zinc_event_pkey;
ALTER TABLE zinc_event DROP COLUMN id;
ALTER TABLE zinc_event RENAME COLUMN numeric_id TO id;
ALTER TABLE zinc_event ADD PRIMARY KEY (id);
CREATE UNIQUE INDEX zinc_event_demo_key ON zinc_event (server_id, demo_key);
