-- Optional minimum connected player count required for a combo to be picked
-- in automatic rotation (NULL = no minimum).
ALTER TABLE zinc_combo
    ADD COLUMN min_players SMALLINT CHECK (min_players IS NULL OR min_players >= 1);
