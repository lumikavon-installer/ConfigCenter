-- Additive only: existing migration text is immutable once it may have run.
-- The app-password verifier and idle auto-lock are removed, so rebuild the
-- settings table without `password_verifier` / `idle_timeout_seconds` while
-- preserving the close-to-tray and autostart preferences.
CREATE TABLE desktop_settings_next (
  singleton INTEGER PRIMARY KEY CHECK(singleton=1),
  close_to_tray INTEGER NOT NULL DEFAULT 1 CHECK(close_to_tray IN (0,1)),
  autostart_enabled INTEGER NOT NULL DEFAULT 1 CHECK(autostart_enabled IN (0,1)),
  updated_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT INTO desktop_settings_next(singleton,close_to_tray,autostart_enabled,updated_at)
  SELECT singleton,close_to_tray,autostart_enabled,updated_at FROM desktop_settings;
DROP TABLE desktop_settings;
ALTER TABLE desktop_settings_next RENAME TO desktop_settings;
