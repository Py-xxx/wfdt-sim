-- v3: the app's own data (Milestone 4). A re-sync replaces the imported
-- tables only; these survive it.

-- Saved builds, by name.
CREATE TABLE builds (
    name        TEXT PRIMARY KEY COLLATE NOCASE,
    weapon      TEXT NOT NULL,
    build       TEXT NOT NULL,          -- the Build JSON
    notes       TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- Background work (optimizer searches). Progress and partial results are
-- written as the job runs so anyone reading the file can follow it.
CREATE TABLE jobs (
    id            INTEGER PRIMARY KEY,
    kind          TEXT NOT NULL,
    status        TEXT NOT NULL,        -- queued, running, done, failed, cancelled, interrupted
    input         TEXT NOT NULL,
    data_version  INTEGER,
    stage         TEXT,
    progress      REAL NOT NULL DEFAULT 0,
    partial       TEXT,
    result        TEXT,
    error         TEXT,
    created_at    TEXT NOT NULL,
    started_at    TEXT,
    finished_at   TEXT
);

-- Every simulation, calculation or search result, with what is needed to
-- replay it exactly: its input (including the seed) and the data version.
CREATE TABLE runs (
    id            INTEGER PRIMARY KEY,
    kind          TEXT NOT NULL,        -- sim, calc, optimize, compare, explain
    input         TEXT NOT NULL,
    seed          INTEGER,
    data_version  INTEGER,
    engine        TEXT NOT NULL,        -- engine version that produced it
    summary       TEXT NOT NULL,
    result        TEXT,
    job_id        INTEGER REFERENCES jobs(id),
    created_at    TEXT NOT NULL
);
CREATE INDEX runs_kind ON runs(kind, id);
