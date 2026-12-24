-- Special events (e.g. 24h endurance) and their per-lap records.
--
-- An event is activated manually by an admin (`!event start <id>`) and closed
-- manually (`!event end`). While active, completed laps are appended to
-- `zinc_event_lap` so progress survives server or bot restarts. When the event
-- window ends, `finished_at` is recorded and the server stays in a quiet
-- post-event state until `!event end`.

CREATE TABLE zinc_event (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    -- Tagged event configuration JSONB (`EventConfig`, e.g. `{"format":"endurance","track":"ky2","hours":24}`).
    config JSONB NOT NULL,
    active BOOLEAN NOT NULL DEFAULT FALSE,
    -- Advertised planned start time (from YAML catalogue), if scheduled in advance.
    scheduled_at TIMESTAMPTZ,
    started_at TIMESTAMPTZ,
    ends_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ
);

-- At most one special event may be active at a time.
CREATE UNIQUE INDEX zinc_event_single_active_idx
    ON zinc_event (active)
    WHERE active = TRUE;

-- Materialized allowed ZINC vehicles for each special event (mirroring
-- `zinc_combo_vehicle`), populated when seeding events.
CREATE TABLE zinc_event_vehicle (
    event_id TEXT NOT NULL REFERENCES zinc_event (id) ON DELETE CASCADE,
    zinc_vehicle_id BIGINT NOT NULL REFERENCES zinc_vehicle (id),
    class_name TEXT,
    PRIMARY KEY (event_id, zinc_vehicle_id)
);

-- One completed lap recorded during a special event.
CREATE TABLE zinc_event_lap (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id TEXT NOT NULL REFERENCES zinc_event (id) ON DELETE CASCADE,
    player_id BIGINT NOT NULL REFERENCES player (id),
    zinc_vehicle_id BIGINT NOT NULL REFERENCES zinc_vehicle (id),
    lap_time_ms BIGINT NOT NULL CHECK (lap_time_ms > 0),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX zinc_event_lap_event_player_idx
    ON zinc_event_lap (event_id, player_id);

CREATE INDEX zinc_event_lap_event_recorded_idx
    ON zinc_event_lap (event_id, recorded_at);

-- Incidents recorded during a special event (mirroring `zinc_incident`,
-- keyed by `event_id` instead of `round_id`, with no SR impact).
CREATE TABLE zinc_event_incident (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id TEXT NOT NULL REFERENCES zinc_event (id) ON DELETE CASCADE,
    player_id BIGINT NOT NULL REFERENCES player (id),
    -- The other driver, for a collision with a human.
    other_player_id BIGINT REFERENCES player (id),
    -- yellow_flag, blue_flag, blue_flag_yield, collision, object_hit, penalty or teleport_to_pits.
    kind TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- Metres per second, for contact.
    closing_speed REAL,
    -- Anything else worth keeping, such as the penalty given or object hit.
    detail JSONB
);

CREATE INDEX zinc_event_incident_event_id_idx
    ON zinc_event_incident (event_id);

CREATE INDEX zinc_event_incident_event_player_idx
    ON zinc_event_incident (event_id, player_id);
