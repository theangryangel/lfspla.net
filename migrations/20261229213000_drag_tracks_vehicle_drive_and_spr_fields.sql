-- Drag is an intrinsic property of the track configuration (e.g. AU3).
ALTER TABLE track
    ADD COLUMN is_drag BOOLEAN NOT NULL DEFAULT false;

UPDATE track
SET is_drag = true
WHERE id = 'AU3';

-- Store vehicle drivetrain directly for both standard vehicles and mods.
-- Values match LFS Drivetrain codes: 0 = none, 1 = RWD, 2 = FWD, 3 = AWD.
ALTER TABLE vehicle
    ADD COLUMN drive SMALLINT CHECK (drive IS NULL OR drive BETWEEN 0 AND 3);

UPDATE vehicle SET drive = 2 WHERE id IN ('UF1', 'XFG', 'FXO', 'UFR', 'XFR');
UPDATE vehicle SET drive = 3 WHERE id IN ('RB4', 'FXR');
UPDATE vehicle SET drive = 1 WHERE id IN (
    'XRG', 'XRT', 'LX4', 'LX6', 'RAC', 'FZ5', 'MRT',
    'FBM', 'FOX', 'FO8', 'BF1', 'XRR', 'FZR'
);

UPDATE vehicle
SET drive = (metadata->'vehicle'->>'drive')::SMALLINT
WHERE kind = 'mod'
  AND drive IS NULL
  AND metadata->'vehicle'->>'drive' ~ '^[0-3]$';

-- Persist additional SPR header metadata useful across circuit and drag replays.
ALTER TABLE hotlap
    ADD COLUMN wind TEXT CHECK (wind IS NULL OR wind IN ('none', 'weak', 'strong')),
    ADD COLUMN added_mass SMALLINT CHECK (added_mass IS NULL OR added_mass >= 0),
    ADD COLUMN intake_restriction SMALLINT CHECK (intake_restriction IS NULL OR intake_restriction BETWEEN 0 AND 50);

-- Drag charts live directly on the era without a benchmark ranking.
-- Removing drag rankings cascades only ranking_chart_membership, preserving
-- existing AU3 charts, hotlaps, personal bests, and SPR attachments.
DELETE FROM ranking WHERE discipline = 'drag';
ALTER TABLE ranking DROP COLUMN discipline;
