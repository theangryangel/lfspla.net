-- Backfill vehicle classes for standard Live for Speed vehicles.
-- Values match LFS VehicleClass codes:
--   2 = saloon_car, 4 = formula, 5 = gt, 10 = formula1, 11 = formula_sae.
UPDATE vehicle
SET class = 2
WHERE id IN ('UF1', 'XFG', 'XRG', 'XRT', 'RB4', 'FXO', 'LX4', 'LX6', 'RAC', 'FZ5');

UPDATE vehicle
SET class = 5
WHERE id IN ('UFR', 'XFR', 'FXR', 'XRR', 'FZR');

UPDATE vehicle
SET class = 4
WHERE id IN ('FBM', 'FOX', 'FO8');

UPDATE vehicle
SET class = 11
WHERE id = 'MRT';

UPDATE vehicle
SET class = 10
WHERE id = 'BF1';
