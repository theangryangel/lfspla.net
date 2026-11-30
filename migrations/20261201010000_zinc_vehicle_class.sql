-- First-class vehicle classes for ZINC's licence ladder and combos.

CREATE TABLE zinc_vehicle_class (
    name TEXT PRIMARY KEY,
    description TEXT,
    sort_order SMALLINT NOT NULL DEFAULT 0
);

ALTER TABLE zinc_vehicle
    ADD COLUMN class TEXT REFERENCES zinc_vehicle_class (name) ON DELETE SET NULL;

CREATE INDEX zinc_vehicle_class_idx
    ON zinc_vehicle (class)
    WHERE class IS NOT NULL;

ALTER TABLE zinc_combo_vehicle
    DROP COLUMN class;
