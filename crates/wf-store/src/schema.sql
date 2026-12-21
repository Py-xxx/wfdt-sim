-- Schema v1: data layer.
-- Raw layer keeps exactly what each source said; merged layer is rebuilt
-- from it on every import, with provenance per field.

CREATE TABLE data_versions (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at       TEXT NOT NULL,
    index_hash       TEXT NOT NULL,
    manifest_hashes  TEXT NOT NULL,   -- JSON object: file -> hash
    wiki_revisions   TEXT NOT NULL    -- JSON object: page -> revision id
);

-- Last imported hash per source document; drives "sync only when changed".
CREATE TABLE sync_state (
    source      TEXT NOT NULL,        -- public_export | wiki
    name        TEXT NOT NULL,        -- manifest file or wiki page
    hash        TEXT NOT NULL,        -- export hash or wiki revision id
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (source, name)
);

-- Full downloaded documents, so a re-merge never needs the network.
CREATE TABLE source_files (
    source      TEXT NOT NULL,
    name        TEXT NOT NULL,
    hash        TEXT NOT NULL,
    content     BLOB NOT NULL,
    fetched_at  TEXT NOT NULL,
    PRIMARY KEY (source, name)
);

-- One raw entry per item per source document, as JSON.
CREATE TABLE source_records (
    source      TEXT NOT NULL,
    document    TEXT NOT NULL,        -- locator incl. hash / revision
    key         TEXT NOT NULL,        -- uniqueName, or wiki table key
    item_id     TEXT,                 -- joined ItemId, when known
    raw_json    TEXT NOT NULL,
    PRIMARY KEY (source, document, key)
);
CREATE INDEX source_records_item ON source_records(item_id);

CREATE TABLE weapons (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    slot          TEXT NOT NULL,
    class         TEXT,
    trigger_type  TEXT,
    magazine      REAL,
    reload_time   REAL,
    reload_style  TEXT,
    ammo_max      REAL,
    disposition   REAL,
    mastery       INTEGER,
    has_incarnon  INTEGER NOT NULL,
    data_version  INTEGER NOT NULL REFERENCES data_versions(id),
    record        TEXT NOT NULL       -- full wf_core::Weapon as JSON
);
CREATE INDEX weapons_name ON weapons(name COLLATE NOCASE);

CREATE TABLE attacks (
    weapon_id        TEXT NOT NULL REFERENCES weapons(id),
    idx              INTEGER NOT NULL,
    name             TEXT NOT NULL,
    form             TEXT NOT NULL,
    shot_type        TEXT,
    total_damage     REAL NOT NULL,
    damage           TEXT NOT NULL,   -- JSON object: type -> value
    crit_chance      REAL,
    crit_multiplier  REAL,
    status_chance    REAL,
    fire_rate        REAL,
    multishot        REAL,
    PRIMARY KEY (weapon_id, idx)
);

CREATE TABLE mods (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    polarity        TEXT NOT NULL,
    rarity          TEXT NOT NULL,
    base_drain      INTEGER NOT NULL,
    max_rank        INTEGER NOT NULL,
    mod_type        TEXT,
    compat_name     TEXT,
    conflict_group  TEXT,
    set_id          TEXT,
    is_exilus       INTEGER NOT NULL,
    is_augment      INTEGER NOT NULL,
    data_version    INTEGER NOT NULL REFERENCES data_versions(id),
    record          TEXT NOT NULL
);
CREATE INDEX mods_name ON mods(name COLLATE NOCASE);
CREATE INDEX mods_conflict ON mods(conflict_group);

-- Parsed stats per rank, flat for SQL.
CREATE TABLE mod_stats (
    mod_id     TEXT NOT NULL REFERENCES mods(id),
    rank       INTEGER NOT NULL,
    line       INTEGER NOT NULL,
    stat       TEXT NOT NULL,         -- JSON of wf_core::Stat
    value      REAL NOT NULL,
    percent    INTEGER NOT NULL,
    condition  TEXT,
    raw        TEXT NOT NULL,
    PRIMARY KEY (mod_id, rank, line)
);

CREATE TABLE warframes (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL,
    health        REAL NOT NULL,
    shield        REAL NOT NULL,
    armor         REAL NOT NULL,
    energy        REAL NOT NULL,
    sprint_speed  REAL,
    data_version  INTEGER NOT NULL REFERENCES data_versions(id),
    record        TEXT NOT NULL
);
CREATE INDEX warframes_name ON warframes(name COLLATE NOCASE);

CREATE TABLE field_provenance (
    entity_id    TEXT NOT NULL,
    entity_kind  TEXT NOT NULL,
    field        TEXT NOT NULL,
    source       TEXT NOT NULL,
    locator      TEXT NOT NULL,
    value_json   TEXT NOT NULL,
    PRIMARY KEY (entity_id, field)
);

CREATE TABLE conflicts (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_id    TEXT NOT NULL,
    entity_kind  TEXT NOT NULL,
    field        TEXT NOT NULL,
    resolution   TEXT NOT NULL,
    values_json  TEXT NOT NULL,       -- JSON array of [source_ref, value]
    data_version INTEGER NOT NULL REFERENCES data_versions(id)
);
CREATE INDEX conflicts_entity ON conflicts(entity_id);

-- Licensing: wiki content is CC BY-SA and needs attribution.
CREATE TABLE attribution (
    source  TEXT PRIMARY KEY,
    text    TEXT NOT NULL,
    url     TEXT NOT NULL
);
