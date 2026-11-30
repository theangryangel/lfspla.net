-- Link recorded ZINC rounds to their combo and record each entrant's
-- ZINC vehicle variant, per-combo class, and class finishing position.

ALTER TABLE zinc_round
    ADD COLUMN combo_id TEXT REFERENCES zinc_combo (id) ON DELETE SET NULL;

CREATE INDEX zinc_round_combo_id_idx
    ON zinc_round (combo_id)
    WHERE combo_id IS NOT NULL;

ALTER TABLE zinc_round_entry
    ADD COLUMN zinc_vehicle_id TEXT REFERENCES zinc_vehicle (id) ON DELETE SET NULL,
    ADD COLUMN class TEXT,
    ADD COLUMN class_position SMALLINT;

CREATE INDEX zinc_round_entry_zinc_vehicle_id_idx
    ON zinc_round_entry (zinc_vehicle_id)
    WHERE zinc_vehicle_id IS NOT NULL;
