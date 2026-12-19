ALTER TABLE era
    ADD COLUMN opens_at TIMESTAMPTZ,
    ADD COLUMN closes_at TIMESTAMPTZ,
    ADD CONSTRAINT era_open_window_check CHECK (
        closes_at IS NULL OR (opens_at IS NOT NULL AND opens_at < closes_at)
    );

-- Preserve currently open eras; closed eras remain NULL/NULL (closed).
UPDATE era SET opens_at = NOW() WHERE open;

ALTER TABLE era DROP COLUMN open;

CREATE FUNCTION is_open(e era) RETURNS BOOLEAN
LANGUAGE SQL STABLE AS $$
    SELECT e.opens_at IS NOT NULL
        AND NOW() >= e.opens_at
        AND (e.closes_at IS NULL OR NOW() < e.closes_at);
$$;
