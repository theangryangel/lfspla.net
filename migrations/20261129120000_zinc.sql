-- ZINC results and tracking. What ZINC races, and its licence ladder, live in
-- the config file; these tables record what actually ran. A race is written
-- whole once it has results, so there are no partial rows.

-- One race.
CREATE TABLE zinc_round (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    track_id TEXT NOT NULL REFERENCES track (id),
    -- The layout loaded when the race started, if any.
    layout TEXT,
    -- untimed, practice, laps or hours; race_length is the count for the last two.
    race_length_kind TEXT NOT NULL,
    race_length INTEGER,
    started_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX zinc_round_started_at_idx ON zinc_round (started_at);

-- One player's race in a round.
CREATE TABLE zinc_round_entry (
    round_id BIGINT NOT NULL REFERENCES zinc_round (id) ON DELETE CASCADE,
    player_id BIGINT NOT NULL REFERENCES player (id),
    vehicle_id TEXT NOT NULL REFERENCES vehicle (id),
    -- From 1, once LFS has set the grid.
    grid_position SMALLINT,
    -- finished or dnf.
    status TEXT NOT NULL,
    -- Classified position from 1, once LFS confirms the result.
    finish_position SMALLINT,
    -- LFS's RaceConfirmFlags bits, once finished.
    confirm_flags INTEGER,
    race_time_ms BIGINT,
    -- Their fastest completed lap, and which lap it was (from 1). Race laps as
    -- LFS timed them: not validated like hotlaps.
    best_lap_ms BIGINT,
    best_lap_number SMALLINT,
    laps_done INTEGER NOT NULL,
    pit_stops INTEGER NOT NULL,
    -- As awarded by the rules at the time.
    points INTEGER NOT NULL,
    PRIMARY KEY (round_id, player_id)
);

CREATE INDEX zinc_round_entry_player_id_idx ON zinc_round_entry (player_id);
CREATE INDEX zinc_round_track_id_idx ON zinc_round (track_id);

-- Something that happened to a player while racing.
CREATE TABLE zinc_incident (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    round_id BIGINT NOT NULL REFERENCES zinc_round (id) ON DELETE CASCADE,
    player_id BIGINT NOT NULL REFERENCES player (id),
    -- The other driver, for a collision with a human.
    other_player_id BIGINT REFERENCES player (id),
    -- yellow_flag, blue_flag, collision, object_hit, penalty or teleport_to_pits.
    kind TEXT NOT NULL,
    -- The lap in progress, from 1.
    lap INTEGER,
    occurred_at TIMESTAMPTZ NOT NULL,
    -- Metres per second, for contact.
    closing_speed REAL,
    -- Anything else worth keeping, such as the penalty given.
    detail JSONB
);

CREATE INDEX zinc_incident_round_id_idx ON zinc_incident (round_id);
CREATE INDEX zinc_incident_player_id_idx ON zinc_incident (player_id);
