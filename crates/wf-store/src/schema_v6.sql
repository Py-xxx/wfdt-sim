-- Schema v6: user settings from the desktop app. MCP tools use them as
-- defaults when a request leaves a value out (realism, survival target,
-- named scenarios). Keys: 'realism', 'survival_target', 'scenario:<name>'.

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,          -- JSON
    updated_at TEXT NOT NULL
);
