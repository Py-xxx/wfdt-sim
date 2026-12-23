-- v8: favourite saved builds (listed first).
ALTER TABLE builds ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0;
