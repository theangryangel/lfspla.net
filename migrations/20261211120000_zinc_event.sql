-- An event is one occurrence, independent of Zinc race results. Scheduling is
-- informational; an administrator explicitly activates and pauses events.
CREATE TABLE zinc_event (
    id TEXT PRIMARY KEY CHECK (id ~ '^[a-z0-9][a-z0-9-]*$'),
    server_id TEXT NOT NULL CHECK (length(btrim(server_id)) > 0),
    title TEXT NOT NULL CHECK (length(btrim(title)) > 0),
    description TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'scheduled',
    config JSONB NOT NULL DEFAULT '{}',
    scheduled_start_at TIMESTAMPTZ,
    scheduled_end_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (scheduled_end_at IS NULL OR scheduled_start_at IS NULL
        OR scheduled_end_at > scheduled_start_at)
);

-- The persisted active event is the desired server mode. No active event
-- means normal Zinc, including after a process or InSim restart.
CREATE UNIQUE INDEX zinc_event_one_active_per_server
    ON zinc_event (server_id) WHERE status = 'active';
CREATE INDEX zinc_event_schedule ON zinc_event (server_id, scheduled_start_at);
