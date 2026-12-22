-- v7: companions (Milestone 8a).
CREATE TABLE companions (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL,
    health        REAL,
    shield        REAL,
    armor         REAL,
    data_version  INTEGER NOT NULL REFERENCES data_versions(id),
    record        TEXT NOT NULL
);
CREATE INDEX companions_name ON companions(name COLLATE NOCASE);
