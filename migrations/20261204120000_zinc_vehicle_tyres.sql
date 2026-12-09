-- Empty choices preserve unrestricted tyre selection for existing vehicles.
ALTER TABLE zinc_vehicle
    ADD COLUMN tyres JSONB NOT NULL DEFAULT '[]'::jsonb
    CHECK (jsonb_typeof(tyres) = 'array');
