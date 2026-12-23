//! The app's own data: saved builds, background jobs and stored runs
//! (schema v3). Values are stored as JSON text; callers own their shapes.

use crate::{now, Store};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedBuild {
    pub name: String,
    pub weapon: String,
    pub build: Value,
    pub notes: Option<String>,
    /// Favourites are listed first.
    #[serde(default)]
    pub favorite: bool,
    pub created_at: String,
    pub updated_at: String,
}

const BUILD_COLS: &str = "name, weapon, build, notes, favorite, created_at, updated_at";

fn build_row(r: &Row) -> rusqlite::Result<SavedBuild> {
    Ok(SavedBuild {
        name: r.get(0)?,
        weapon: r.get(1)?,
        build: json(Some(r.get(2)?))?.unwrap_or(Value::Null),
        notes: r.get(3)?,
        favorite: r.get::<_, i64>(4)? != 0,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
    /// The process that ran it stopped before it finished.
    Interrupted,
}

impl JobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Done => "done",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
            JobStatus::Interrupted => "interrupted",
        }
    }
    pub fn parse(s: &str) -> Option<JobStatus> {
        Some(match s {
            "queued" => JobStatus::Queued,
            "running" => JobStatus::Running,
            "done" => JobStatus::Done,
            "failed" => JobStatus::Failed,
            "cancelled" => JobStatus::Cancelled,
            "interrupted" => JobStatus::Interrupted,
            _ => return None,
        })
    }
    pub fn finished(self) -> bool {
        !matches!(self, JobStatus::Queued | JobStatus::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    pub kind: String,
    pub status: JobStatus,
    pub input: Value,
    pub data_version: Option<i64>,
    pub stage: Option<String>,
    pub progress: f64,
    pub partial: Option<Value>,
    pub result: Option<Value>,
    pub error: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: i64,
    pub kind: String,
    pub input: Value,
    pub seed: Option<u64>,
    pub data_version: Option<i64>,
    pub engine: String,
    pub summary: Value,
    pub result: Option<Value>,
    pub job_id: Option<i64>,
    pub created_at: String,
}

fn json(s: Option<String>) -> rusqlite::Result<Option<Value>> {
    s.map(|s| serde_json::from_str(&s).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))).transpose()
}

fn job_row(r: &Row) -> rusqlite::Result<Job> {
    let status: String = r.get(2)?;
    Ok(Job {
        id: r.get(0)?,
        kind: r.get(1)?,
        status: JobStatus::parse(&status).unwrap_or(JobStatus::Failed),
        input: json(Some(r.get(3)?))?.unwrap_or(Value::Null),
        data_version: r.get(4)?,
        stage: r.get(5)?,
        progress: r.get(6)?,
        partial: json(r.get(7)?)?,
        result: json(r.get(8)?)?,
        error: r.get(9)?,
        created_at: r.get(10)?,
        started_at: r.get(11)?,
        finished_at: r.get(12)?,
    })
}

const JOB_COLS: &str =
    "id, kind, status, input, data_version, stage, progress, partial, result, error, created_at, started_at, finished_at";

fn run_row(r: &Row) -> rusqlite::Result<RunRecord> {
    Ok(RunRecord {
        id: r.get(0)?,
        kind: r.get(1)?,
        input: json(Some(r.get(2)?))?.unwrap_or(Value::Null),
        seed: r.get::<_, Option<i64>>(3)?.map(|s| s as u64),
        data_version: r.get(4)?,
        engine: r.get(5)?,
        summary: json(Some(r.get(6)?))?.unwrap_or(Value::Null),
        result: json(r.get(7)?)?,
        job_id: r.get(8)?,
        created_at: r.get(9)?,
    })
}

const RUN_COLS: &str = "id, kind, input, seed, data_version, engine, summary, result, job_id, created_at";

impl Store {
    // ---- saved builds -----------------------------------------------------

    /// Saves (or replaces) a build under `name`.
    pub fn save_build(&self, name: &str, weapon: &str, build: &Value, notes: Option<&str>) -> Result<SavedBuild> {
        if name.trim().is_empty() {
            bail!("a saved build needs a name");
        }
        let t = now();
        self.conn.execute(
            "INSERT INTO builds(name, weapon, build, notes, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(name) DO UPDATE SET weapon = ?2, build = ?3, notes = ?4, updated_at = ?5",
            params![name.trim(), weapon, build.to_string(), notes, t],
        )?;
        self.saved_build(name)?.context("build vanished after saving")
    }

    pub fn saved_build(&self, name: &str) -> Result<Option<SavedBuild>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {BUILD_COLS} FROM builds WHERE name = ?1"), params![name.trim()], build_row)
            .optional()?)
    }

    /// Favourites first, then the most recently changed.
    pub fn saved_builds(&self) -> Result<Vec<SavedBuild>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {BUILD_COLS} FROM builds ORDER BY favorite DESC, updated_at DESC, name"))?;
        let rows = st.query_map([], build_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes a saved build; false when there was none by that name.
    pub fn delete_build(&self, name: &str) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM builds WHERE name = ?1", params![name.trim()])? > 0)
    }

    /// Renames a saved build, refusing a name another build already has.
    pub fn rename_build(&self, name: &str, new_name: &str) -> Result<SavedBuild> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            bail!("a saved build needs a name");
        }
        let old = self.saved_build(name)?.with_context(|| format!("no saved build named {name:?}"))?;
        if let Some(other) = self.saved_build(new_name)? {
            if !other.name.eq_ignore_ascii_case(&old.name) {
                bail!("a build named {:?} already exists", other.name);
            }
        }
        self.conn.execute(
            "UPDATE builds SET name = ?2, updated_at = ?3 WHERE name = ?1",
            params![old.name, new_name, now()],
        )?;
        self.saved_build(new_name)?.context("build vanished after renaming")
    }

    /// Marks or unmarks a saved build as a favourite.
    pub fn set_build_favorite(&self, name: &str, favorite: bool) -> Result<bool> {
        Ok(self
            .conn
            .execute("UPDATE builds SET favorite = ?2 WHERE name = ?1", params![name.trim(), favorite as i64])?
            > 0)
    }

    // ---- jobs ----------------------------------------------------------------

    pub fn create_job(&self, kind: &str, input: &Value, data_version: Option<i64>) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO jobs(kind, status, input, data_version, created_at) VALUES (?1, 'queued', ?2, ?3, ?4)",
            params![kind, input.to_string(), data_version, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn job(&self, id: i64) -> Result<Option<Job>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {JOB_COLS} FROM jobs WHERE id = ?1"), params![id], job_row)
            .optional()?)
    }

    /// Most recent first.
    pub fn jobs(&self, limit: usize) -> Result<Vec<Job>> {
        let mut st = self.conn.prepare(&format!("SELECT {JOB_COLS} FROM jobs ORDER BY id DESC LIMIT ?1"))?;
        let rows = st.query_map(params![limit as i64], job_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn job_started(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE jobs SET status = 'running', started_at = ?2 WHERE id = ?1 AND status = 'queued'",
            params![id, now()],
        )?;
        Ok(())
    }

    /// Progress (0..1), the current stage and the best results so far.
    pub fn job_progress(&self, id: i64, stage: &str, progress: f64, partial: Option<&Value>) -> Result<()> {
        self.conn.execute(
            "UPDATE jobs SET stage = ?2, progress = ?3, partial = COALESCE(?4, partial) WHERE id = ?1",
            params![id, stage, progress.clamp(0.0, 1.0), partial.map(Value::to_string)],
        )?;
        Ok(())
    }

    pub fn job_finished(&self, id: i64, status: JobStatus, result: Option<&Value>, error: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE jobs SET status = ?2, result = ?3, error = ?4, finished_at = ?5,
                    progress = CASE WHEN ?2 = 'done' THEN 1 ELSE progress END
             WHERE id = ?1",
            params![id, status.as_str(), result.map(Value::to_string), error, now()],
        )?;
        Ok(())
    }

    /// Jobs a previous process left running can never finish: mark them.
    pub fn interrupt_stale_jobs(&self) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE jobs SET status = 'interrupted', finished_at = ?1 WHERE status IN ('queued', 'running')",
            params![now()],
        )?)
    }

    // ---- runs --------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn record_run(
        &self,
        kind: &str,
        input: &Value,
        seed: Option<u64>,
        data_version: Option<i64>,
        engine: &str,
        summary: &Value,
        result: Option<&Value>,
        job_id: Option<i64>,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO runs(kind, input, seed, data_version, engine, summary, result, job_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                kind,
                input.to_string(),
                seed.map(|s| s as i64),
                data_version,
                engine,
                summary.to_string(),
                result.map(Value::to_string),
                job_id,
                now()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn run(&self, id: i64) -> Result<Option<RunRecord>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {RUN_COLS} FROM runs WHERE id = ?1"), params![id], run_row)
            .optional()?)
    }

    pub fn runs(&self, kind: Option<&str>, limit: usize) -> Result<Vec<RunRecord>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {RUN_COLS} FROM runs WHERE ?1 IS NULL OR kind = ?1 ORDER BY id DESC LIMIT ?2"))?;
        let rows = st.query_map(params![kind, limit as i64], run_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestRecord {
    pub id: i64,
    pub kind: String,
    pub subject: String,
    pub plan: Value,
    pub status: String,
    pub observations: Option<Value>,
    pub verdict: Option<Value>,
    pub data_version: Option<i64>,
    pub created_at: String,
    pub recorded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchNote {
    pub id: i64,
    pub data_version: Option<i64>,
    pub title: String,
    pub url: String,
    pub flagged: Value,
    pub read_at: String,
}

fn test_row(r: &Row) -> rusqlite::Result<TestRecord> {
    Ok(TestRecord {
        id: r.get(0)?,
        kind: r.get(1)?,
        subject: r.get(2)?,
        plan: json(Some(r.get(3)?))?.unwrap_or(Value::Null),
        status: r.get(4)?,
        observations: json(r.get(5)?)?,
        verdict: json(r.get(6)?)?,
        data_version: r.get(7)?,
        created_at: r.get(8)?,
        recorded_at: r.get(9)?,
    })
}

const TEST_COLS: &str = "id, kind, subject, plan, status, observations, verdict, data_version, created_at, recorded_at";

impl Store {
    // ---- calibration ------------------------------------------------------

    /// Rule overrides as stored: rule id -> (JSON value, updated_at).
    pub fn rule_overrides(&self) -> Result<Vec<(String, Value, String)>> {
        let mut st = self.conn.prepare("SELECT rule_id, value, updated_at FROM rule_overrides ORDER BY rule_id")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, json(Some(r.get(1)?))?.unwrap_or(Value::Null), r.get::<_, String>(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_rule_override(&self, rule_id: &str, value: Option<&Value>) -> Result<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT INTO rule_overrides(rule_id, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(rule_id) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![rule_id, v.to_string(), now()],
            )?,
            None => self.conn.execute("DELETE FROM rule_overrides WHERE rule_id = ?1", params![rule_id])?,
        };
        Ok(())
    }

    // ---- settings -----------------------------------------------------------

    /// One setting's JSON value.
    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let v: Option<String> =
            self.conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).optional()?;
        Ok(v.map(|v| serde_json::from_str(&v)).transpose()?)
    }

    /// All settings: key -> (value, updated_at).
    pub fn settings(&self) -> Result<Vec<(String, Value, String)>> {
        let mut st = self.conn.prepare("SELECT key, value, updated_at FROM settings ORDER BY key")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, json(Some(r.get(1)?))?.unwrap_or(Value::Null), r.get::<_, String>(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sets a setting, or removes it with `None` (back to the built-in default).
    pub fn set_setting(&self, key: &str, value: Option<&Value>) -> Result<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, v.to_string(), now()],
            )?,
            None => self.conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?,
        };
        Ok(())
    }

    pub fn create_test(&self, kind: &str, subject: &str, plan: &Value, data_version: Option<i64>) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO tests(kind, subject, plan, status, data_version, created_at) VALUES (?1, ?2, ?3, 'planned', ?4, ?5)",
            params![kind, subject, plan.to_string(), data_version, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn test(&self, id: i64) -> Result<Option<TestRecord>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {TEST_COLS} FROM tests WHERE id = ?1"), params![id], test_row)
            .optional()?)
    }

    /// Tests, newest first; `subject` filters to one rule or build.
    pub fn tests(&self, subject: Option<&str>, limit: usize) -> Result<Vec<TestRecord>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {TEST_COLS} FROM tests WHERE ?1 IS NULL OR subject = ?1 ORDER BY id DESC LIMIT ?2"
        ))?;
        let rows = st.query_map(params![subject, limit as i64], test_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn record_test(&self, id: i64, observations: &Value, verdict: &Value, data_version: Option<i64>) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE tests SET status = 'recorded', observations = ?2, verdict = ?3, data_version = ?4, recorded_at = ?5
             WHERE id = ?1",
            params![id, observations.to_string(), verdict.to_string(), data_version, now()],
        )?;
        if n == 0 {
            bail!("no test {id}");
        }
        Ok(())
    }

    pub fn record_run_rules(&self, run_id: i64, rules: &[&str]) -> Result<()> {
        let mut st = self.conn.prepare("INSERT OR IGNORE INTO run_rules(run_id, rule_id) VALUES (?1, ?2)")?;
        for r in rules {
            st.execute(params![run_id, r])?;
        }
        Ok(())
    }

    /// Stored runs that used any of `rules`, with the rules they used from
    /// that list, newest first.
    pub fn runs_using(&self, rules: &[String], limit: usize) -> Result<Vec<(RunRecord, Vec<String>)>> {
        let mut out: Vec<(RunRecord, Vec<String>)> = Vec::new();
        if rules.is_empty() {
            return Ok(out);
        }
        let marks = vec!["?"; rules.len()].join(",");
        let mut st = self.conn.prepare(&format!(
            "SELECT run_id, group_concat(rule_id, ',') FROM run_rules WHERE rule_id IN ({marks})
             GROUP BY run_id ORDER BY run_id DESC LIMIT {limit}"
        ))?;
        let rows: Vec<(i64, String)> = st
            .query_map(rusqlite::params_from_iter(rules.iter()), |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, list) in rows {
            if let Some(run) = self.run(id)? {
                out.push((run, list.split(',').map(str::to_string).collect()));
            }
        }
        Ok(out)
    }

    pub fn add_patch_note(&self, data_version: Option<i64>, title: &str, url: &str, flagged: &Value) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO patch_notes(data_version, title, url, flagged, read_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![data_version, title, url, flagged.to_string(), now()],
        )?;
        Ok(n > 0)
    }

    pub fn patch_notes(&self, limit: usize) -> Result<Vec<PatchNote>> {
        let mut st = self.conn.prepare(
            "SELECT id, data_version, title, url, flagged, read_at FROM patch_notes ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit as i64], |r| {
            Ok(PatchNote {
                id: r.get(0)?,
                data_version: r.get(1)?,
                title: r.get(2)?,
                url: r.get(3)?,
                flagged: json(Some(r.get(4)?))?.unwrap_or(Value::Null),
                read_at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- abilities and scripts ------------------------------------------

    /// Stored ability revisions: name -> revision.
    pub fn ability_revisions(&self) -> Result<BTreeMap<String, String>> {
        let mut st = self.conn.prepare("SELECT name, revision FROM abilities")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_ability(&self, a: &wf_core::Ability, page: &str, revision: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO abilities(name, frame, page, revision, data, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(name) DO UPDATE SET frame = excluded.frame, page = excluded.page,
               revision = excluded.revision, data = excluded.data, fetched_at = excluded.fetched_at",
            params![a.name, a.frame, page, revision, serde_json::to_string(a)?, now()],
        )?;
        Ok(())
    }

    /// An ability by name, case-insensitive.
    pub fn ability(&self, name: &str) -> Result<Option<wf_core::Ability>> {
        let s: Option<String> = self
            .conn
            .query_row("SELECT data FROM abilities WHERE name = ?1 COLLATE NOCASE", params![name], |r| r.get(0))
            .optional()?;
        Ok(match s {
            Some(s) => Some(serde_json::from_str(&s)?),
            None => None,
        })
    }

    pub fn abilities_of(&self, frame: &str) -> Result<Vec<wf_core::Ability>> {
        let mut st = self.conn.prepare("SELECT data FROM abilities WHERE frame = ?1 COLLATE NOCASE ORDER BY name")?;
        let rows = st.query_map(params![frame], |r| r.get::<_, String>(0))?;
        let mut v = Vec::new();
        for s in rows {
            v.push(serde_json::from_str(&s?)?);
        }
        Ok(v)
    }

    /// Every stored ability, by name.
    pub fn abilities(&self) -> Result<Vec<wf_core::Ability>> {
        let mut st = self.conn.prepare("SELECT data FROM abilities ORDER BY name")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        let mut v = Vec::new();
        for s in rows {
            v.push(serde_json::from_str(&s?)?);
        }
        Ok(v)
    }

    pub fn ability_count(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT count(*) FROM abilities", [], |r| r.get(0))?)
    }

    /// Saves a new draft version of an ability's script; returns its id.
    pub fn add_script(&self, ability: &str, source: &str, note: Option<&str>) -> Result<ScriptRecord> {
        let version: i64 = self.conn.query_row(
            "SELECT coalesce(max(version), 0) + 1 FROM scripts WHERE ability = ?1 COLLATE NOCASE",
            params![ability],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO scripts(ability, version, source, status, note, created_at) VALUES (?1, ?2, ?3, 'draft', ?4, ?5)",
            params![ability, version, source, note, now()],
        )?;
        let id = self.conn.last_insert_rowid();
        self.script(id)?.context("script just written is missing")
    }

    pub fn script(&self, id: i64) -> Result<Option<ScriptRecord>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, ability, version, source, status, validation, note, created_at FROM scripts WHERE id = ?1",
                params![id],
                script_row,
            )
            .optional()?)
    }

    /// Scripts, newest first; only one ability's when given.
    pub fn scripts(&self, ability: Option<&str>) -> Result<Vec<ScriptRecord>> {
        let mut st = self.conn.prepare(
            "SELECT id, ability, version, source, status, validation, note, created_at FROM scripts
             WHERE ?1 IS NULL OR ability = ?1 COLLATE NOCASE ORDER BY id DESC",
        )?;
        let rows = st.query_map(params![ability], script_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_script_validation(&self, id: i64, status: &str, validation: &Value) -> Result<()> {
        self.conn.execute(
            "UPDATE scripts SET status = ?2, validation = ?3 WHERE id = ?1",
            params![id, status, validation.to_string()],
        )?;
        Ok(())
    }

    /// Makes a validated script the one in use for its ability; the
    /// previously promoted version is retired.
    pub fn promote_script(&mut self, id: i64) -> Result<ScriptRecord> {
        let s = self.script(id)?.with_context(|| format!("no script {id}"))?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE scripts SET status = 'retired' WHERE ability = ?1 COLLATE NOCASE AND status = 'promoted'",
            params![s.ability],
        )?;
        tx.execute("UPDATE scripts SET status = 'promoted' WHERE id = ?1", params![id])?;
        tx.commit()?;
        self.script(id)?.context("script vanished")
    }

    /// Promoted scripts: ability -> source.
    pub fn promoted_scripts(&self) -> Result<BTreeMap<String, String>> {
        let mut st = self.conn.prepare("SELECT ability, source FROM scripts WHERE status = 'promoted'")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptRecord {
    pub id: i64,
    pub ability: String,
    pub version: i64,
    pub source: String,
    pub status: String,
    pub validation: Option<Value>,
    pub note: Option<String>,
    pub created_at: String,
}

fn script_row(r: &rusqlite::Row) -> rusqlite::Result<ScriptRecord> {
    Ok(ScriptRecord {
        id: r.get(0)?,
        ability: r.get(1)?,
        version: r.get(2)?,
        source: r.get(3)?,
        status: r.get(4)?,
        validation: json(r.get(5)?)?,
        note: r.get(6)?,
        created_at: r.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calibration_round_trip() {
        let s = Store::open_in_memory().unwrap();
        s.set_rule_override("dot.first_tick", Some(&json!({"status": "measured"}))).unwrap();
        assert_eq!(s.rule_overrides().unwrap()[0].0, "dot.first_tick");
        let t = s.create_test("rule", "dot.first_tick", &json!({"steps": []}), Some(1)).unwrap();
        s.record_test(t, &json!([{"what": "ticks", "value": 7}]), &json!({"verdict": "alternative"}), Some(1)).unwrap();
        assert_eq!(s.test(t).unwrap().unwrap().status, "recorded");
        let run = s.record_run("evaluate", &json!({}), Some(1), Some(1), "e", &json!({}), None, None).unwrap();
        s.record_run_rules(run, &["dot.first_tick", "dot.tick"]).unwrap();
        let hit = s.runs_using(&["dot.first_tick".into()], 10).unwrap();
        assert_eq!((hit.len(), hit[0].1.clone()), (1, vec!["dot.first_tick".to_string()]));
        assert!(s.add_patch_note(Some(1), "Update 41", "https://x", &json!([])).unwrap());
        assert!(!s.add_patch_note(Some(1), "Update 41", "https://x", &json!([])).unwrap());
    }

    #[test]
    fn settings_round_trip() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.setting("realism").unwrap(), None);
        s.set_setting("realism", Some(&json!("perfect"))).unwrap();
        s.set_setting("realism", Some(&json!({"preset": "casual"}))).unwrap();
        assert_eq!(s.setting("realism").unwrap(), Some(json!({"preset": "casual"})));
        s.set_setting("survival_target", Some(&json!(0.9))).unwrap();
        assert_eq!(s.settings().unwrap().len(), 2);
        s.set_setting("realism", None).unwrap();
        assert_eq!(s.setting("realism").unwrap(), None);
    }

    #[test]
    fn builds_jobs_and_runs_round_trip() {
        let s = Store::open_in_memory().unwrap();
        let b = json!({"weapon": "Braton", "mods": [{"mod": "Serration"}]});
        s.save_build("braton test", "Braton", &b, None).unwrap();
        s.save_build("Braton Test", "Braton", &b, Some("renamed case")).unwrap();
        let all = s.saved_builds().unwrap();
        assert_eq!(all.len(), 1, "names are case-insensitive");
        assert_eq!(all[0].notes.as_deref(), Some("renamed case"));

        s.save_build("Soma", "Soma", &b, None).unwrap();
        assert!(s.set_build_favorite("braton test", true).unwrap());
        assert_eq!(s.saved_builds().unwrap()[0].name, "braton test", "favourites first");
        assert!(s.rename_build("Soma", "braton TEST").is_err(), "a name already taken");
        let r = s.rename_build("braton test", "Braton steel path").unwrap();
        assert!(r.favorite, "renaming keeps the favourite");
        s.save_build("Braton steel path", "Braton", &b, Some("again")).unwrap();
        assert!(s.saved_build("braton steel path").unwrap().unwrap().favorite, "saving keeps it too");
        assert!(s.delete_build("SOMA").unwrap());
        assert!(!s.delete_build("Soma").unwrap());
        assert_eq!(s.saved_builds().unwrap().len(), 1);

        let id = s.create_job("optimize", &json!({"weapon": "Braton"}), Some(3)).unwrap();
        s.job_started(id).unwrap();
        s.job_progress(id, "screening", 0.4, Some(&json!([1, 2]))).unwrap();
        s.job_progress(id, "simulating", 0.7, None).unwrap();
        let j = s.job(id).unwrap().unwrap();
        assert_eq!(
            (j.status, j.stage.as_deref(), j.partial),
            (JobStatus::Running, Some("simulating"), Some(json!([1, 2])))
        );
        s.job_finished(id, JobStatus::Done, Some(&json!({"top": []})), None).unwrap();
        assert_eq!(s.job(id).unwrap().unwrap().progress, 1.0);

        let other = s.create_job("optimize", &json!({}), None).unwrap();
        assert_eq!(s.interrupt_stale_jobs().unwrap(), 1);
        assert_eq!(s.job(other).unwrap().unwrap().status, JobStatus::Interrupted);

        let r = s.record_run("sim", &b, Some(7), Some(3), "0.1.0", &json!({"dps": 1}), None, Some(id)).unwrap();
        let rec = s.run(r).unwrap().unwrap();
        assert_eq!((rec.seed, rec.job_id, rec.input), (Some(7), Some(id), b));
        assert_eq!(s.runs(Some("sim"), 10).unwrap().len(), 1);
        assert!(s.runs(Some("calc"), 10).unwrap().is_empty());
    }
}
