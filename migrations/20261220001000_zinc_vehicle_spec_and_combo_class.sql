-- Migrate zinc_vehicle to a BIGSERIAL primary key uniquely identified by its
-- mechanical spec (vehicle_id, h_mass, h_tres, tyres) with an `active` flag,
-- move class membership to zinc_vehicle_class_vehicle, and add zinc_combo_class
-- plus optional class_name on zinc_combo_vehicle.

-- 1. Canonicalize existing tyre arrays (sorted element order) so JSONB equality
--    matches regardless of original YAML ordering.
UPDATE zinc_vehicle
SET tyres = COALESCE(
    (SELECT jsonb_agg(elem ORDER BY elem) FROM jsonb_array_elements(tyres) AS elem),
    '[]'::jsonb
)
WHERE jsonb_array_length(tyres) > 1;

-- 2. Defensively merge any existing duplicate specs before adding UNIQUE.
WITH canonical AS (
    SELECT id AS old_id,
           MIN(id) OVER (PARTITION BY vehicle_id, h_mass, h_tres, tyres) AS keep_id
    FROM zinc_vehicle
),
dups AS (
    SELECT old_id, keep_id FROM canonical WHERE old_id <> keep_id
)
UPDATE zinc_round_entry e
SET zinc_vehicle_id = d.keep_id
FROM dups d
WHERE e.zinc_vehicle_id = d.old_id;

WITH canonical AS (
    SELECT id AS old_id,
           MIN(id) OVER (PARTITION BY vehicle_id, h_mass, h_tres, tyres) AS keep_id
    FROM zinc_vehicle
),
dups AS (
    SELECT old_id, keep_id FROM canonical WHERE old_id <> keep_id
)
INSERT INTO zinc_combo_vehicle (combo_id, zinc_vehicle_id)
SELECT cv.combo_id, d.keep_id
FROM zinc_combo_vehicle cv
JOIN dups d ON d.old_id = cv.zinc_vehicle_id
ON CONFLICT DO NOTHING;

WITH canonical AS (
    SELECT id AS old_id,
           MIN(id) OVER (PARTITION BY vehicle_id, h_mass, h_tres, tyres) AS keep_id
    FROM zinc_vehicle
),
dups AS (
    SELECT old_id FROM canonical WHERE old_id <> keep_id
)
DELETE FROM zinc_vehicle v
USING dups d
WHERE v.id = d.old_id;

-- 3. Assign surrogate BIGSERIAL ids and active flag on zinc_vehicle.
ALTER TABLE zinc_vehicle
    ADD COLUMN new_id BIGSERIAL NOT NULL,
    ADD COLUMN active BOOLEAN NOT NULL DEFAULT TRUE;

-- 4. Remap zinc_round_entry.zinc_vehicle_id from TEXT to BIGINT.
ALTER TABLE zinc_round_entry
    ADD COLUMN new_zinc_vehicle_id BIGINT;

UPDATE zinc_round_entry e
SET new_zinc_vehicle_id = v.new_id
FROM zinc_vehicle v
WHERE e.zinc_vehicle_id = v.id;

DROP INDEX IF EXISTS zinc_round_entry_zinc_vehicle_id_idx;

ALTER TABLE zinc_round_entry
    DROP COLUMN zinc_vehicle_id;

ALTER TABLE zinc_round_entry
    RENAME COLUMN new_zinc_vehicle_id TO zinc_vehicle_id;

-- 5. Remap zinc_combo_vehicle.zinc_vehicle_id from TEXT to BIGINT and preserve
--    optional class_name for class-subset combos.
ALTER TABLE zinc_combo_vehicle
    ADD COLUMN new_zinc_vehicle_id BIGINT,
    ADD COLUMN class_name TEXT REFERENCES zinc_vehicle_class (name) ON DELETE SET NULL;

UPDATE zinc_combo_vehicle cv
SET new_zinc_vehicle_id = v.new_id,
    class_name = v.class
FROM zinc_vehicle v
WHERE cv.zinc_vehicle_id = v.id;

ALTER TABLE zinc_combo_vehicle
    DROP CONSTRAINT zinc_combo_vehicle_pkey,
    DROP COLUMN zinc_vehicle_id;

ALTER TABLE zinc_combo_vehicle
    RENAME COLUMN new_zinc_vehicle_id TO zinc_vehicle_id;

ALTER TABLE zinc_combo_vehicle
    ALTER COLUMN zinc_vehicle_id SET NOT NULL,
    ADD PRIMARY KEY (combo_id, zinc_vehicle_id);

-- 6. Create zinc_vehicle_class_vehicle and backfill from zinc_vehicle.class.
CREATE TABLE zinc_vehicle_class_vehicle (
    class_name TEXT NOT NULL REFERENCES zinc_vehicle_class (name) ON DELETE CASCADE,
    zinc_vehicle_id BIGINT NOT NULL,
    PRIMARY KEY (class_name, zinc_vehicle_id)
);

INSERT INTO zinc_vehicle_class_vehicle (class_name, zinc_vehicle_id)
SELECT class, new_id
FROM zinc_vehicle
WHERE class IS NOT NULL;

-- 7. Swap zinc_vehicle PK to BIGINT, drop old text id, name & class, add unique spec.
DROP INDEX IF EXISTS zinc_vehicle_class_idx;

ALTER TABLE zinc_vehicle
    DROP CONSTRAINT zinc_vehicle_pkey,
    DROP COLUMN id,
    DROP COLUMN name,
    DROP COLUMN class;

ALTER TABLE zinc_vehicle
    RENAME COLUMN new_id TO id;

ALTER TABLE zinc_vehicle
    ADD PRIMARY KEY (id);

ALTER SEQUENCE zinc_vehicle_new_id_seq RENAME TO zinc_vehicle_id_seq;

CREATE UNIQUE INDEX zinc_vehicle_spec_uidx
    ON zinc_vehicle (vehicle_id, h_mass, h_tres, tyres);

ALTER TABLE zinc_round_entry
    ADD CONSTRAINT zinc_round_entry_zinc_vehicle_id_fkey
        FOREIGN KEY (zinc_vehicle_id) REFERENCES zinc_vehicle (id) ON DELETE SET NULL;

CREATE INDEX zinc_round_entry_zinc_vehicle_id_idx
    ON zinc_round_entry (zinc_vehicle_id)
    WHERE zinc_vehicle_id IS NOT NULL;

ALTER TABLE zinc_combo_vehicle
    ADD CONSTRAINT zinc_combo_vehicle_zinc_vehicle_id_fkey
        FOREIGN KEY (zinc_vehicle_id) REFERENCES zinc_vehicle (id) ON DELETE CASCADE;

ALTER TABLE zinc_vehicle_class_vehicle
    ADD CONSTRAINT zinc_vehicle_class_vehicle_zinc_vehicle_id_fkey
        FOREIGN KEY (zinc_vehicle_id) REFERENCES zinc_vehicle (id) ON DELETE CASCADE;

CREATE INDEX zinc_vehicle_class_vehicle_vehicle_idx
    ON zinc_vehicle_class_vehicle (zinc_vehicle_id);

-- 8. First-class combo-to-class membership table.
CREATE TABLE zinc_combo_class (
    combo_id TEXT NOT NULL REFERENCES zinc_combo (id) ON DELETE CASCADE,
    class_name TEXT NOT NULL REFERENCES zinc_vehicle_class (name) ON DELETE CASCADE,
    PRIMARY KEY (combo_id, class_name)
);

CREATE INDEX zinc_combo_class_class_name_idx
    ON zinc_combo_class (class_name);
