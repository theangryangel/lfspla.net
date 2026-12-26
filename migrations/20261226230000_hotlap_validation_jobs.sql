-- Backfill active pending uploads into the generic job queue before dropping queue columns.
-- Match lfsplanet_jobs::Identity::Exact (sha256 of `<kind>:<compact json>`).
INSERT INTO job (kind, identity_key, payload, attempt_count, max_attempts, run_at, error_detail)
SELECT
    'hotlap.validate',
    encode(sha256(('hotlap.validate:{"hotlap_id":' || id || '}')::bytea), 'hex'),
    jsonb_build_object('hotlap_id', id),
    attempt_count,
    5,
    COALESCE(next_attempt_at, now()),
    error_detail
FROM hotlap
WHERE source = 'upload'
  AND state = 'pending'
  AND attempt_count < 5
ON CONFLICT (kind, identity_key)
    WHERE identity_key IS NOT NULL AND state IN ('pending', 'running')
    DO NOTHING;

DROP INDEX hotlap_validation_queue_idx;

ALTER TABLE hotlap
    DROP CONSTRAINT hotlap_lifecycle_source_check,
    DROP COLUMN attempt_count,
    DROP COLUMN next_attempt_at,
    DROP COLUMN started_at,
    ADD CONSTRAINT hotlap_lifecycle_source_check CHECK (
        source = 'upload'
        OR (source IN ('lfsworld_v1', 'demo') AND state = 'valid'
            AND hlvc_result_code IS NULL AND finished_at IS NULL)
    );
