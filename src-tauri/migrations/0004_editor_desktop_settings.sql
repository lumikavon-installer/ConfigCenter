-- Additive only: existing migration text is immutable once it may have run.
-- The legacy `format` column remains JSON for compatibility; `content_format`
-- is the authoritative format for all new reads and writes.
ALTER TABLE configs ADD COLUMN content_format TEXT NOT NULL DEFAULT 'json'
  CHECK(content_format IN ('json','yaml'));
UPDATE configs SET content_format=format WHERE content_format='json';

CREATE TABLE desktop_settings (
  singleton INTEGER PRIMARY KEY CHECK(singleton=1),
  close_to_tray INTEGER NOT NULL DEFAULT 1 CHECK(close_to_tray IN (0,1)),
  idle_timeout_seconds INTEGER NOT NULL DEFAULT 300
    CHECK(idle_timeout_seconds BETWEEN 60 AND 86400),
  password_verifier TEXT,
  updated_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT OR IGNORE INTO desktop_settings(singleton) VALUES(1);
