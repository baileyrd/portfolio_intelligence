CREATE TABLE registry_snapshots(
 id INTEGER PRIMARY KEY,
 registry_id TEXT NOT NULL,
 digest TEXT NOT NULL UNIQUE,
 payload BLOB NOT NULL,
 parent_id INTEGER REFERENCES registry_snapshots(id)
);
CREATE INDEX registry_history ON registry_snapshots(registry_id,id);
CREATE TABLE migration_history(version INTEGER PRIMARY KEY, digest TEXT NOT NULL);
CREATE TABLE legacy_inputs(digest TEXT PRIMARY KEY, registry_id TEXT NOT NULL, payload BLOB NOT NULL, destination_id INTEGER NOT NULL REFERENCES registry_snapshots(id), crosswalk_sha256 TEXT NOT NULL);
CREATE TABLE identity_crosswalk(
 digest TEXT NOT NULL REFERENCES legacy_inputs(digest),
 registry_id TEXT NOT NULL, kind TEXT NOT NULL, old_id TEXT NOT NULL, new_id TEXT NOT NULL,
 PRIMARY KEY(digest,kind,old_id), UNIQUE(registry_id,new_id)
);
CREATE TABLE legacy_artifacts(digest TEXT NOT NULL REFERENCES legacy_inputs(digest), evidence_id TEXT NOT NULL, sha256 TEXT NOT NULL, payload BLOB NOT NULL, PRIMARY KEY(digest,evidence_id));
