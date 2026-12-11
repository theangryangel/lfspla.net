-- Rankings are derived by each format when read, rather than written and
-- recomputed after each player's improvement. Dropping the column also drops
-- the former ordering index; the primary key already indexes event_id.
ALTER TABLE zinc_event_result DROP COLUMN position;
