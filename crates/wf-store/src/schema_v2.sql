-- v2: enemies (Milestone 3).
CREATE TABLE enemies (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    faction       TEXT NOT NULL,
    kind          TEXT,
    base_level    REAL NOT NULL,
    health        REAL NOT NULL,
    shield        REAL,
    armor         REAL,
    data_version  INTEGER NOT NULL REFERENCES data_versions(id),
    record        TEXT NOT NULL
);
CREATE INDEX enemies_name ON enemies(name COLLATE NOCASE);
CREATE INDEX enemies_faction ON enemies(faction);
