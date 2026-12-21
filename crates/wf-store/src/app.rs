//! The app's own data: saved builds, background jobs and stored runs
//! (schema v3). Values are stored as JSON text; callers own their shapes.

use crate::{now, Store};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedBuild {
    pub name: String,
    pub weapon: String,
    pub build: Value,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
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
            .query_row(
                "SELECT name, weapon, build, notes, created_at, updated_at FROM builds WHERE name = ?1",
                params![name.trim()],
                |r| {
                    Ok(SavedBuild {
                        name: r.get(0)?,
                        weapon: r.get(1)?,
                        build: json(Some(r.get(2)?))?.unwrap_or(Value::Null),
                        notes: r.get(3)?,
                        created_at: r.get(4)?,
                        updated_at: r.get(5)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn saved_builds(&self) -> Result<Vec<SavedBuild>> {
        let mut st = self.conn.prepare(
            "SELECT name, weapon, build, notes, created_at, updated_at FROM builds ORDER BY updated_at DESC, name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SavedBuild {
                name: r.get(0)?,
                weapon: r.get(1)?,
                build: json(Some(r.get(2)?))?.unwrap_or(Value::Null),
                notes: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_jobs_and_runs_round_trip() {
        let s = Store::open_in_memory().unwrap();
        let b = json!({"weapon": "Braton", "mods": [{"mod": "Serration"}]});
        s.save_build("braton test", "Braton", &b, None).unwrap();
        s.save_build("Braton Test", "Braton", &b, Some("renamed case")).unwrap();
        let all = s.saved_builds().unwrap();
        assert_eq!(all.len(), 1, "names are case-insensitive");
        assert_eq!(all[0].notes.as_deref(), Some("renamed case"));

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
