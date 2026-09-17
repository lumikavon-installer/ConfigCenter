-- Persist the autostart preference so both desktop defaults (close-to-tray and
-- silent autostart) are enabled by default and an in-app opt-out survives restarts.
-- Existing installs are migrated to the new defaults as requested.
ALTER TABLE desktop_settings ADD COLUMN autostart_enabled INTEGER NOT NULL DEFAULT 1
  CHECK(autostart_enabled IN (0,1));

UPDATE desktop_settings SET close_to_tray=1, autostart_enabled=1 WHERE singleton=1;
