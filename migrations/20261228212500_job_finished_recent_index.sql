CREATE INDEX job_finished_recent
    ON job (kind, finished_at)
    WHERE state IN ('done', 'failed');
