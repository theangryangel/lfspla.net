-- Cascade deletes from zinc_vehicle to zinc_combo_vehicle, matching combo_id.

ALTER TABLE zinc_combo_vehicle
    DROP CONSTRAINT zinc_combo_vehicle_zinc_vehicle_id_fkey,
    ADD CONSTRAINT zinc_combo_vehicle_zinc_vehicle_id_fkey
        FOREIGN KEY (zinc_vehicle_id) REFERENCES zinc_vehicle (id) ON DELETE CASCADE;
