CREATE TABLE job (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind TEXT NOT NULL CHECK (length(kind) > 0),
    identity_key TEXT,
    payload JSONB NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'running', 'done', 'failed')),
    attempt_count INTEGER NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    max_attempts INTEGER NOT NULL DEFAULT 1 CHECK (max_attempts > 0),
    run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    locked_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error_detail TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX job_pending_claim
    ON job (kind, run_at, id)
    WHERE state = 'pending';

CREATE INDEX job_running_locked
    ON job (kind, locked_at)
    WHERE state = 'running';

CREATE UNIQUE INDEX job_identity_active
    ON job (kind, identity_key)
    WHERE identity_key IS NOT NULL AND state IN ('pending', 'running');
