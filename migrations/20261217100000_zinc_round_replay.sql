ALTER TABLE zinc_round
    ADD COLUMN replay_key TEXT,
    ADD COLUMN replay_attachment_id BIGINT REFERENCES attachment(id) ON DELETE SET NULL;
