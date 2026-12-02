-- Additive only: portable desktop preferences synchronized across devices.
-- Autostart stays local because it describes an OS registration for this machine.
ALTER TABLE desktop_settings ADD COLUMN theme TEXT NOT NULL DEFAULT 'system'
  CHECK(theme IN ('system','light','dark'));
