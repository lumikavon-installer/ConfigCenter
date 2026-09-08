CREATE TABLE dataset_identity (singleton INTEGER PRIMARY KEY CHECK(singleton=1), id TEXT NOT NULL UNIQUE, schema_version INTEGER NOT NULL CHECK(schema_version=1));
CREATE TABLE workspaces (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')));
CREATE TABLE configs (
  id TEXT PRIMARY KEY, dataset_id TEXT NOT NULL REFERENCES dataset_identity(id), workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  name TEXT NOT NULL COLLATE BINARY, format TEXT NOT NULL CHECK(format='json'), current_revision_id TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')), UNIQUE(workspace_id,name),
  FOREIGN KEY(current_revision_id) REFERENCES config_revisions(id) DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE config_revisions (
  id TEXT PRIMARY KEY, config_id TEXT NOT NULL REFERENCES configs(id) DEFERRABLE INITIALLY DEFERRED,
  parent_revision_id TEXT REFERENCES config_revisions(id), body TEXT NOT NULL, body_hash TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX revisions_config ON config_revisions(config_id);
CREATE TRIGGER revisions_no_update BEFORE UPDATE ON config_revisions BEGIN SELECT RAISE(ABORT,'IMMUTABLE_REVISION'); END;
CREATE TRIGGER revisions_no_delete BEFORE DELETE ON config_revisions BEGIN SELECT RAISE(ABORT,'IMMUTABLE_REVISION'); END;
CREATE TABLE audit_events (
  id TEXT PRIMARY KEY, dataset_id TEXT NOT NULL REFERENCES dataset_identity(id), config_id TEXT NOT NULL REFERENCES configs(id),
  correlation_id TEXT NOT NULL, revision_id TEXT NOT NULL REFERENCES config_revisions(id), parent_revision_id TEXT REFERENCES config_revisions(id),
  body_hash TEXT NOT NULL, actor TEXT NOT NULL CHECK(actor='desktop'), action TEXT NOT NULL CHECK(action IN ('create','update')),
  result TEXT NOT NULL CHECK(result='committed'), source TEXT NOT NULL CHECK(source='application'),
  created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')), UNIQUE(dataset_id,config_id,correlation_id)
);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_events BEGIN SELECT RAISE(ABORT,'IMMUTABLE_RECEIPT'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_events BEGIN SELECT RAISE(ABORT,'IMMUTABLE_RECEIPT'); END;
