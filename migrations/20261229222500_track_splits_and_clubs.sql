-- Track split labels and exclusive time club brackets.

ALTER TABLE track
    ADD COLUMN splits JSONB NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(splits) = 'array' AND jsonb_array_length(splits) <= 3),
    ADD COLUMN clubs JSONB NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(clubs) = 'array');

UPDATE track
SET splits = '["1/8 mi"]'::jsonb,
    clubs = '[
        {"id":"sub-9","label":"Sub-9s Club","min_time_ms":null,"max_time_ms":9000},
        {"id":"9s","label":"9-Second Club","min_time_ms":9000,"max_time_ms":10000},
        {"id":"10s","label":"10-Second Club","min_time_ms":10000,"max_time_ms":11000},
        {"id":"11s","label":"11-Second Club","min_time_ms":11000,"max_time_ms":12000},
        {"id":"12s","label":"12-Second Club","min_time_ms":12000,"max_time_ms":13000},
        {"id":"13s","label":"13-Second Club","min_time_ms":13000,"max_time_ms":14000},
        {"id":"14s","label":"14-Second Club","min_time_ms":14000,"max_time_ms":15000}
    ]'::jsonb
WHERE id IN ('AU3', 'AU4');
