-- Additive only: soft-delete marks for configs; migration 0001–0004 text is immutable.
-- A deleted config keeps its row and revisions, sets `name` to a control-character
-- tombstone (`char(31) || id`) so the same name can be re-created, and preserves the
-- original name in `deleted_name`. All reads filter `deleted_at IS NULL`.
ALTER TABLE configs ADD COLUMN deleted_at TEXT;
ALTER TABLE configs ADD COLUMN deleted_name TEXT;
