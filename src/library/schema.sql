CREATE TABLE state (revision INTEGER NOT NULL);
INSERT INTO state VALUES (0);

CREATE TABLE profiles (
    id TEXT PRIMARY KEY NOT NULL,
    source TEXT NOT NULL,
    root TEXT NOT NULL,
    enabled INTEGER NOT NULL,
    scanned INTEGER
);
CREATE TABLE games (
    id TEXT PRIMARY KEY NOT NULL,
    profile TEXT NOT NULL REFERENCES profiles,
    external_key TEXT NOT NULL,
    metadata TEXT NOT NULL,
    available INTEGER NOT NULL,
    added INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    local_last INTEGER,
    local_seconds INTEGER CHECK(local_seconds IS NULL OR (typeof(local_seconds)='integer' AND local_seconds >= 0)),
    UNIQUE(profile, external_key)
);
CREATE TABLE preferences (
    game TEXT PRIMARY KEY NOT NULL REFERENCES games ON DELETE CASCADE,
    overrides TEXT NOT NULL
);

CREATE TABLE playlists (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized TEXT NOT NULL UNIQUE,
    revision INTEGER NOT NULL
);
CREATE TABLE entries (
    playlist TEXT NOT NULL REFERENCES playlists ON DELETE CASCADE,
    game TEXT NOT NULL REFERENCES games ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK(position >= 0),
    PRIMARY KEY(playlist, game),
    UNIQUE(playlist, position)
);
CREATE INDEX game_playlists ON entries(game);

CREATE TABLE batch (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    id TEXT NOT NULL UNIQUE,
    prior TEXT NOT NULL
);
CREATE TABLE imported (
    batch TEXT NOT NULL REFERENCES batch(id) ON DELETE CASCADE,
    game TEXT PRIMARY KEY NOT NULL REFERENCES games ON DELETE CASCADE,
    initial_revision INTEGER NOT NULL
);

CREATE TABLE attempts (
    id TEXT PRIMARY KEY NOT NULL,
    game TEXT NOT NULL REFERENCES games ON DELETE CASCADE,
    owner TEXT NOT NULL,
    requested INTEGER NOT NULL,
    result TEXT NOT NULL,
    dispatched INTEGER
);
CREATE INDEX game_attempts ON attempts(game);
CREATE TABLE sessions (
    attempt TEXT PRIMARY KEY NOT NULL REFERENCES attempts ON DELETE CASCADE,
    evidence TEXT NOT NULL,
    start INTEGER NOT NULL,
    end INTEGER,
    seconds INTEGER
);

CREATE TABLE legacy (
    dataset TEXT NOT NULL,
    original TEXT NOT NULL,
    game TEXT NOT NULL UNIQUE REFERENCES games ON DELETE CASCADE,
    PRIMARY KEY(dataset, original)
);
PRAGMA user_version = 1;
