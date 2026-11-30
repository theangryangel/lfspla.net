ALTER TABLE era
    ADD COLUMN description TEXT
    CHECK (description IS NULL OR btrim(description) <> '');
