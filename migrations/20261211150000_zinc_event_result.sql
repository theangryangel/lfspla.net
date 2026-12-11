CREATE TABLE zinc_event_result (
    event_id BIGINT NOT NULL REFERENCES zinc_event(id) ON DELETE CASCADE,
    player_id BIGINT NOT NULL REFERENCES player(id),
    position INTEGER,
    data JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, player_id)
);

-- Tied positions are valid; unclassified entries sort after classified ones.
CREATE INDEX zinc_event_result_order ON zinc_event_result (event_id, position, player_id);
