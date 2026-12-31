ALTER TABLE state ADD COLUMN auto_add INTEGER NOT NULL DEFAULT 1 CHECK(auto_add IN (0,1));

CREATE TABLE exclusions (
    profile TEXT NOT NULL REFERENCES profiles,
    external_key TEXT NOT NULL,
    batch TEXT REFERENCES batch(id) ON DELETE SET NULL,
    PRIMARY KEY(profile, external_key)
);
PRAGMA user_version = 2;
