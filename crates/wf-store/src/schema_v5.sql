-- Schema v5: Warframe abilities (numbers from each ability's wiki article)
-- and ability scripts written through the MCP server.

CREATE TABLE abilities (
    name       TEXT PRIMARY KEY,
    frame      TEXT,
    page       TEXT NOT NULL,          -- article title after redirects
    revision   TEXT NOT NULL,
    data       TEXT NOT NULL,          -- JSON: wf_core::Ability
    fetched_at TEXT NOT NULL
);

CREATE TABLE scripts (
    id          INTEGER PRIMARY KEY,
    ability     TEXT NOT NULL,         -- ability name the script implements
    version     INTEGER NOT NULL,
    source      TEXT NOT NULL,         -- Rhai
    status      TEXT NOT NULL,         -- 'draft', 'validated', 'promoted', 'retired'
    validation  TEXT,                  -- JSON: last validate_script result
    note        TEXT,
    created_at  TEXT NOT NULL,
    UNIQUE(ability, version)
);
