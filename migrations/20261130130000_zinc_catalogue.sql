-- ZINC's seeded catalogue:
--   zinc_vehicle: licence ladder entries (base vehicle + optional name/points)
--   zinc_track:   distinct circuits (base track + optional layout/name/times)
--   zinc_combo:   a race pairing a zinc_track with vehicles/classes and length

CREATE TABLE zinc_vehicle (
    id TEXT PRIMARY KEY,
    vehicle_id TEXT NOT NULL REFERENCES vehicle (id),
    name TEXT,
    points_required INTEGER NOT NULL DEFAULT 0 CHECK (points_required >= 0),
    h_mass SMALLINT NOT NULL DEFAULT 0 CHECK (h_mass BETWEEN 0 AND 200),
    h_tres SMALLINT NOT NULL DEFAULT 0 CHECK (h_tres BETWEEN 0 AND 50),
    min_safety_rating SMALLINT CHECK (min_safety_rating BETWEEN 0 AND 499)
);

CREATE INDEX zinc_vehicle_points_required_idx ON zinc_vehicle (points_required, id);

CREATE TABLE zinc_track (
    id TEXT PRIMARY KEY,
    track_id TEXT NOT NULL REFERENCES track (id),
    name TEXT,
    layout TEXT,
    times JSONB NOT NULL DEFAULT '[]'::jsonb,
    safety_mode TEXT NOT NULL DEFAULT 'standard' CHECK (safety_mode IN ('standard', 'relaxed', 'suspended'))
);

CREATE TABLE zinc_combo (
    id TEXT PRIMARY KEY,
    zinc_track_id TEXT NOT NULL REFERENCES zinc_track (id),
    race_length_kind TEXT NOT NULL,
    race_length INTEGER NOT NULL,
    wind SMALLINT NOT NULL DEFAULT 0 CHECK (wind >= 0 AND wind <= 255),
    start_order TEXT NOT NULL DEFAULT 'finish',
    must_pit BOOLEAN NOT NULL DEFAULT FALSE,
    races INTEGER NOT NULL DEFAULT 1 CHECK (races > 0),
    times JSONB,
    safety_mode TEXT CHECK (safety_mode IN ('standard', 'relaxed', 'suspended')),
    min_safety_rating SMALLINT CHECK (min_safety_rating BETWEEN 0 AND 499),
    enabled BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE zinc_combo_vehicle (
    combo_id TEXT NOT NULL REFERENCES zinc_combo (id) ON DELETE CASCADE,
    zinc_vehicle_id TEXT NOT NULL REFERENCES zinc_vehicle (id),
    class TEXT,
    PRIMARY KEY (combo_id, zinc_vehicle_id)
);

CREATE INDEX zinc_combo_vehicle_combo_id_idx ON zinc_combo_vehicle (combo_id);
