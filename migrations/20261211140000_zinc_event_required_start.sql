-- Every event occurrence has a schedule. Existing undated records use their
-- creation time, bounded by any advertised end so the interval stays valid.
UPDATE zinc_event
SET scheduled_start_at = CASE
    WHEN scheduled_end_at IS NULL THEN created_at
    ELSE LEAST(created_at, scheduled_end_at - INTERVAL '1 microsecond')
END
WHERE scheduled_start_at IS NULL;
ALTER TABLE zinc_event ALTER COLUMN scheduled_start_at SET NOT NULL;
