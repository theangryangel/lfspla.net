DROP INDEX IF EXISTS hotlap_raf_attachment_idx;

ALTER TABLE hotlap
    DROP COLUMN raf_attachment_id;
