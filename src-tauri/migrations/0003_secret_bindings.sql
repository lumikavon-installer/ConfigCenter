-- Safety reservations outlive every failed/cancelled attempt and are never recycled.
CREATE TABLE crypto_nonce_reservations (
  id TEXT PRIMARY KEY, key_domain TEXT NOT NULL, purpose TEXT NOT NULL CHECK(purpose IN ('workspace-dek-wrap','secret-field')),
  nonce BLOB NOT NULL CHECK(length(nonce)=12), UNIQUE(key_domain,purpose,nonce), UNIQUE(id,key_domain,purpose,nonce)
);
CREATE TRIGGER nonce_no_update BEFORE UPDATE ON crypto_nonce_reservations BEGIN SELECT RAISE(ABORT,'IMMUTABLE_NONCE'); END;
CREATE TRIGGER nonce_no_delete BEFORE DELETE ON crypto_nonce_reservations BEGIN SELECT RAISE(ABORT,'IMMUTABLE_NONCE'); END;
CREATE TABLE keysets (
  id TEXT PRIMARY KEY, dataset_id TEXT NOT NULL REFERENCES dataset_identity(id),
  workspace_id TEXT NOT NULL UNIQUE REFERENCES workspaces(id), root_version INTEGER NOT NULL CHECK(root_version=1),
  wrap_domain TEXT NOT NULL, wrap_purpose TEXT NOT NULL DEFAULT 'workspace-dek-wrap' CHECK(wrap_purpose='workspace-dek-wrap'),
  reservation_id TEXT NOT NULL UNIQUE, nonce BLOB NOT NULL CHECK(length(nonce)=12), wrapped_dek BLOB NOT NULL CHECK(length(wrapped_dek)=48),
  CHECK(wrap_domain=dataset_id || ':root:1'),
  FOREIGN KEY(reservation_id,wrap_domain,wrap_purpose,nonce) REFERENCES crypto_nonce_reservations(id,key_domain,purpose,nonce),
  UNIQUE(id,dataset_id,workspace_id)
);
CREATE TABLE secret_ciphertexts (
  id TEXT PRIMARY KEY, dataset_id TEXT NOT NULL, workspace_id TEXT NOT NULL, config_id TEXT NOT NULL REFERENCES configs(id) DEFERRABLE INITIALLY DEFERRED,
  field_path TEXT NOT NULL, keyset_id TEXT NOT NULL, generation INTEGER NOT NULL CHECK(generation=1),
  field_domain TEXT NOT NULL, field_purpose TEXT NOT NULL DEFAULT 'secret-field' CHECK(field_purpose='secret-field'),
  reservation_id TEXT NOT NULL UNIQUE, nonce BLOB NOT NULL CHECK(length(nonce)=12), ciphertext BLOB NOT NULL CHECK(length(ciphertext)>16 AND length(ciphertext)<=65552),
  CHECK(field_domain=keyset_id), FOREIGN KEY(keyset_id,dataset_id,workspace_id) REFERENCES keysets(id,dataset_id,workspace_id),
  FOREIGN KEY(reservation_id,field_domain,field_purpose,nonce) REFERENCES crypto_nonce_reservations(id,key_domain,purpose,nonce),
  UNIQUE(id,config_id,field_path,keyset_id,generation)
);
CREATE TABLE secret_bindings (
  config_id TEXT NOT NULL REFERENCES configs(id) DEFERRABLE INITIALLY DEFERRED, field_path TEXT NOT NULL,
  secret_id TEXT NOT NULL UNIQUE, keyset_id TEXT NOT NULL, generation INTEGER NOT NULL CHECK(generation=1),
  PRIMARY KEY(config_id,field_path),
  FOREIGN KEY(secret_id,config_id,field_path,keyset_id,generation) REFERENCES secret_ciphertexts(id,config_id,field_path,keyset_id,generation)
);
CREATE TRIGGER keysets_no_update BEFORE UPDATE ON keysets BEGIN SELECT RAISE(ABORT,'IMMUTABLE_KEYSET'); END;
CREATE TRIGGER keysets_no_delete BEFORE DELETE ON keysets BEGIN SELECT RAISE(ABORT,'IMMUTABLE_KEYSET'); END;
CREATE TRIGGER ciphertext_no_update BEFORE UPDATE ON secret_ciphertexts BEGIN SELECT RAISE(ABORT,'IMMUTABLE_CIPHERTEXT'); END;
CREATE TRIGGER ciphertext_no_delete BEFORE DELETE ON secret_ciphertexts BEGIN SELECT RAISE(ABORT,'IMMUTABLE_CIPHERTEXT'); END;
CREATE TRIGGER bindings_no_update BEFORE UPDATE ON secret_bindings BEGIN SELECT RAISE(ABORT,'IMMUTABLE_BINDING'); END;
CREATE TRIGGER bindings_no_delete BEFORE DELETE ON secret_bindings BEGIN SELECT RAISE(ABORT,'IMMUTABLE_BINDING'); END;
