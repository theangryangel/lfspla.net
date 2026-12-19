-- Remove points and safety rating access gates from ZINC vehicles and combos.
-- Points and safety rating remain tracked on races and standings.

DROP INDEX IF EXISTS zinc_vehicle_points_required_idx;

ALTER TABLE zinc_vehicle
    DROP COLUMN points_required,
    DROP COLUMN min_safety_rating;

ALTER TABLE zinc_combo
    DROP COLUMN min_safety_rating;
