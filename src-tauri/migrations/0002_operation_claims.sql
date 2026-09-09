-- Admission identities are distinct from committed success receipts.
-- Their presence never proves a save committed or rolled back.
CREATE TABLE operation_claims (
  dataset_id TEXT NOT NULL,
  workspace_id TEXT NOT NULL,
  config_id TEXT NOT NULL,
  correlation_id TEXT NOT NULL,
  PRIMARY KEY(dataset_id,workspace_id,config_id,correlation_id)
);
CREATE TRIGGER claims_no_update BEFORE UPDATE ON operation_claims BEGIN SELECT RAISE(ABORT,'IMMUTABLE_CLAIM'); END;
CREATE TRIGGER claims_no_delete BEFORE DELETE ON operation_claims BEGIN SELECT RAISE(ABORT,'IMMUTABLE_CLAIM'); END;
