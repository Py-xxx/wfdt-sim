-- Schema v4: calibration. What tests established about rules, the tests
-- themselves, which rules each stored run used, and patch notes read.

CREATE TABLE rule_overrides (
    rule_id    TEXT PRIMARY KEY,
    value      TEXT NOT NULL,          -- JSON: wf_engine::rules::Override
    updated_at TEXT NOT NULL
);

CREATE TABLE tests (
    id           INTEGER PRIMARY KEY,
    kind         TEXT NOT NULL,        -- 'rule' or 'build'
    subject      TEXT NOT NULL,        -- rule id or build label
    plan         TEXT NOT NULL,        -- JSON: the recipe and predictions
    status       TEXT NOT NULL,        -- 'planned' or 'recorded'
    observations TEXT,                 -- JSON
    verdict      TEXT,                 -- JSON
    data_version INTEGER,
    created_at   TEXT NOT NULL,
    recorded_at  TEXT
);
CREATE INDEX tests_subject ON tests(subject);

CREATE TABLE run_rules (
    run_id  INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    rule_id TEXT NOT NULL,
    PRIMARY KEY (run_id, rule_id)
);
CREATE INDEX run_rules_rule ON run_rules(rule_id);

CREATE TABLE patch_notes (
    id           INTEGER PRIMARY KEY,
    data_version INTEGER,
    title        TEXT NOT NULL,
    url          TEXT NOT NULL,
    flagged      TEXT NOT NULL,        -- JSON: [{rule, why}]
    read_at      TEXT NOT NULL,
    UNIQUE (url)
);
