ALTER TABLE zinc_combo
    ADD COLUMN weight DOUBLE PRECISION NOT NULL DEFAULT 1.0
        CHECK (weight >= 0.0);
