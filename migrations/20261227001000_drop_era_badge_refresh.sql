-- Move any pending badge refreshes into the generic job queue before dropping the dedicated table.
-- Match lfsplanet_jobs::Identity::Exact (sha256 of `<kind>:<compact json>`).
INSERT INTO job (kind, identity_key, payload, max_attempts)
SELECT
    'hotlap.rebuild_badges',
    encode(sha256(('hotlap.rebuild_badges:{"era_id":' || era_id || '}')::bytea), 'hex'),
    jsonb_build_object('era_id', era_id),
    5
FROM era_badge_refresh
ON CONFLICT (kind, identity_key)
    WHERE identity_key IS NOT NULL AND state = 'pending'
    DO NOTHING;

DROP TABLE era_badge_refresh;
