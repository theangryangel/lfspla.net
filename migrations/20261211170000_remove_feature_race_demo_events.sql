-- Feature races are deferred. Remove only their synthetic event occurrences;
-- event results follow through the event foreign key's ON DELETE CASCADE.
DELETE FROM zinc_event WHERE kind = 'race' AND demo_key IS NOT NULL;
