//! The desktop app's engine side: Tauri commands over the same SQLite file
//! and the same tool code as the MCP server (`wf_mcp`), so the app shows
//! what Claude runs. The app may save builds; it does not start jobs.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use wf_mcp::{frames, tools};
use wf_store::Store;

mod art;
mod ledger;

type Out = Result<Value, String>;

struct App {
    db: PathBuf,
    failed: art::Failed,
}

/// `WFSIM_DB`, else `data/wfsim.db` in the working folder or a parent,
/// else the repository's copy.
fn find_db() -> PathBuf {
    if let Ok(p) = std::env::var("WFSIM_DB") {
        return PathBuf::from(p);
    }
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            let p = dir.join("data/wfsim.db");
            if p.exists() {
                return p;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/wfsim.db")
}

/// Runs `f` on a blocking thread with a read-only store.
async fn read<F>(app: tauri::State<'_, App>, f: F) -> Out
where
    F: FnOnce(&Store, &Path) -> Out + Send + 'static,
{
    let db = app.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let store = tools::open(&db)?;
        f(&store, &db)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn status(app: tauri::State<'_, App>) -> Out {
    read(app, |s, db| {
        let mut v = tools::data_status(s)?;
        let jobs = s.jobs(500).map_err(tools::err)?;
        let running = jobs.iter().filter(|j| !j.status.finished()).count();
        v["db"] = json!(db.display().to_string());
        v["app"] = json!({
            "jobs": jobs.len(), "running": running,
            "builds": s.saved_builds().map_err(tools::err)?.len(),
            "runs": s.runs(None, 100_000).map_err(tools::err)?.len(),
        });
        Ok(v)
    })
    .await
}

/// Jobs, newest first, without their (large) inputs and results.
#[tauri::command]
async fn jobs(app: tauri::State<'_, App>, limit: Option<usize>) -> Out {
    read(app, move |s, _| {
        let list: Vec<Value> = s
            .jobs(limit.unwrap_or(100))
            .map_err(tools::err)?
            .into_iter()
            .map(|j| {
                json!({
                    "id": j.id, "kind": j.kind, "status": j.status.as_str(), "stage": j.stage,
                    "progress": j.progress, "error": j.error, "created_at": j.created_at,
                    "started_at": j.started_at, "finished_at": j.finished_at,
                    "subject": j.input.get("weapon").or_else(|| j.input.pointer("/build/weapon")).cloned(),
                    "has_result": j.result.is_some(),
                })
            })
            .collect();
        Ok(json!(list))
    })
    .await
}

/// One job: its input, live partial results and, when done, the ranked builds.
#[tauri::command]
async fn job(app: tauri::State<'_, App>, id: i64) -> Out {
    read(app, move |s, _| {
        let j = s.job(id).map_err(tools::err)?.ok_or_else(|| format!("no job {id}"))?;
        let mut v = serde_json::to_value(&j).map_err(tools::err)?;
        v["status"] = json!(j.status.as_str());
        if let Some(r) = &j.result {
            v["summary"] = tools::compact_opt(r);
        }
        Ok(v)
    })
    .await
}

#[tauri::command]
async fn builds(app: tauri::State<'_, App>) -> Out {
    read(app, |s, _| serde_json::to_value(s.saved_builds().map_err(tools::err)?).map_err(tools::err)).await
}

/// What a build does: one hit, and for a Warframe its stats, casts and EHP.
#[tauri::command]
async fn build_detail(app: tauri::State<'_, App>, build: Value) -> Out {
    read(app, move |s, _| {
        let b = tools::build_arg(s, &build)?;
        let bv = serde_json::to_value(&b).map_err(tools::err)?;
        let mut v = json!({"build": bv});
        v["hit"] = tools::compute_hit(s, &bv, &None, false).unwrap_or_else(|e| json!({"error": e}));
        if b.frame.is_some() {
            v["frame"] = frames::frame_stats(s, &bv).unwrap_or_else(|e| json!({"error": e}));
            v["survival"] = frames::survival(s, &bv, None, 100.0).unwrap_or_else(|e| json!({"error": e}));
        }
        if b.companion.is_some() {
            v["companion"] = tools::companion_stats(s, &bv).unwrap_or_else(|e| json!({"error": e}));
        }
        // Each carried weapon's own hit.
        if let Some(l) = &b.loadout {
            let mut out = serde_json::Map::new();
            for (slot, w) in [("primary", &l.primary), ("secondary", &l.secondary), ("melee", &l.melee)] {
                if let Some(w) = w {
                    let wv = serde_json::to_value(w).map_err(tools::err)?;
                    let hit = tools::compute_hit(s, &wv, &None, false).unwrap_or_else(|e| json!({"error": e}));
                    out.insert(slot.into(), json!({"build": wv, "hit": hit}));
                }
            }
            v["loadout"] = Value::Object(out);
        }
        Ok(v)
    })
    .await
}

/// Saves (or overwrites) a build after checking that it resolves.
#[tauri::command]
async fn save_build(app: tauri::State<'_, App>, name: String, build: Value, notes: Option<String>) -> Out {
    let db = app.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("give the build a name".into());
        }
        let store = Store::open(&db).map_err(tools::err)?;
        let b = tools::build_arg(&store, &build)?;
        wf_engine::resolve(&wf_mcp::catalog::StoreCatalog::new(&store), &b)?;
        let v = serde_json::to_value(&b).map_err(tools::err)?;
        let saved = store.save_build(&name, &b.weapon, &v, notes.as_deref()).map_err(tools::err)?;
        Ok(json!({"saved": saved.name}))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Deletes a saved build.
#[tauri::command]
async fn delete_build(app: tauri::State<'_, App>, name: String) -> Out {
    write(app, move |w, _, _| {
        let s = w.lock().map_err(|e| e.to_string())?;
        if !s.delete_build(&name).map_err(tools::err)? {
            return Err(format!("no saved build named {name:?}"));
        }
        Ok(json!({"deleted": name}))
    })
    .await
}

/// Renames a saved build.
#[tauri::command]
async fn rename_build(app: tauri::State<'_, App>, name: String, new_name: String) -> Out {
    write(app, move |w, _, _| {
        let b = w.lock().map_err(|e| e.to_string())?.rename_build(&name, &new_name).map_err(tools::err)?;
        Ok(json!({"renamed": b.name}))
    })
    .await
}

/// Marks or unmarks a saved build as a favourite.
#[tauri::command]
async fn favorite_build(app: tauri::State<'_, App>, name: String, favorite: bool) -> Out {
    write(app, move |w, _, _| {
        w.lock().map_err(|e| e.to_string())?.set_build_favorite(&name, favorite).map_err(tools::err)?;
        Ok(json!({"favorite": favorite}))
    })
    .await
}

#[tauri::command]
async fn runs(app: tauri::State<'_, App>, kind: Option<String>, limit: Option<usize>) -> Out {
    read(app, move |s, _| {
        let list: Vec<Value> = s
            .runs(kind.as_deref(), limit.unwrap_or(200))
            .map_err(tools::err)?
            .into_iter()
            .map(|r| {
                json!({
                    "id": r.id, "kind": r.kind, "seed": r.seed, "created_at": r.created_at, "job_id": r.job_id,
                    "summary": r.summary,
                    "weapon": r.input.pointer("/build/weapon").or_else(|| r.input.get("weapon")).cloned(),
                    "warframe": r.input.pointer("/build/frame/warframe").cloned(),
                    "scenario": r.input.get("scenario").cloned(),
                })
            })
            .collect();
        Ok(json!(list))
    })
    .await
}

/// A stored run in full. Fights are replayed with their seed (same numbers
/// unless data or rules changed since); optimizer runs show their job.
#[tauri::command]
async fn run_report(app: tauri::State<'_, App>, id: i64) -> Out {
    read(app, move |s, _| {
        let run = s.run(id).map_err(tools::err)?.ok_or_else(|| format!("no run {id}"))?;
        let mut v = json!({"id": run.id, "kind": run.kind, "created_at": run.created_at, "summary": run.summary,
            "input": run.input, "seed": run.seed});
        match run.kind.as_str() {
            "evaluate" => {
                let i = &run.input;
                let args = tools::SimArgs {
                    build: i["build"].clone(),
                    scenario: i["scenario"].clone(),
                    realism: (!i["realism"].is_null()).then(|| i["realism"].clone()),
                    runs: i["runs"].as_u64().unwrap_or(200) as u32,
                    seed: run.seed.unwrap_or(1),
                    trace: 0.0,
                };
                let (_, sc, r) = tools::run_sim(s, &args)?;
                v["report"] = serde_json::to_value(&r).map_err(tools::err)?;
                v["headline"] = tools::compact_report(&r, &sc)["headline"].clone();
                let now_dv = s.latest_data_version().ok().flatten().map(|d| d.id);
                v["data_changed"] = json!(run.data_version != now_dv);
            }
            _ => {
                if let Some(jid) = run.job_id {
                    if let Some(j) = s.job(jid).map_err(tools::err)? {
                        v["job"] = j.result.as_ref().map(tools::compact_opt).unwrap_or(Value::Null);
                    }
                }
            }
        }
        Ok(v)
    })
    .await
}

/// Simulates saved builds side by side with one seed.
#[tauri::command]
async fn compare(
    app: tauri::State<'_, App>,
    builds: Vec<Value>,
    scenario: Value,
    realism: Option<Value>,
    runs: Option<u32>,
) -> Out {
    read(app, move |s, _| {
        let (mut scenario, mut realism) = (scenario, realism);
        let mut d = tools::Defaults::default();
        d.realism(s, &mut realism);
        d.scenario(s, &mut scenario)?;
        d.mark(tools::compare_builds(s, &builds, &scenario, &realism, runs.unwrap_or(100), 1))
    })
    .await
}

/// The command palette: saved builds, rules and game items by name.
#[tauri::command]
async fn search(app: tauri::State<'_, App>, query: String) -> Out {
    read(app, move |s, _| {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Ok(json!({"builds": [], "rules": [], "items": []}));
        }
        let builds: Vec<Value> = s
            .saved_builds()
            .map_err(tools::err)?
            .into_iter()
            .filter(|b| b.name.to_ascii_lowercase().contains(&q) || b.weapon.to_ascii_lowercase().contains(&q))
            .take(8)
            .map(|b| json!({"name": b.name, "weapon": b.weapon}))
            .collect();
        let rules: Vec<Value> = wf_engine::rules::RULES
            .iter()
            .filter(|r| r.id.contains(&q) || r.statement.to_ascii_lowercase().contains(&q))
            .take(8)
            .map(|r| json!({"id": r.id, "status": wf_engine::rules::status(r.id), "statement": r.statement}))
            .collect();
        // A few of each kind, so one kind (Prime weapons) can't crowd out the rest.
        let mut items = Vec::new();
        for kind in ["mod", "weapon", "warframe", "enemy", "companion"] {
            if let Some(Value::Array(a)) =
                tools::search_items(s, &q, Some(kind), 6).ok().and_then(|v| v.get("results").cloned())
            {
                items.extend(a);
            }
        }
        Ok(json!({"builds": builds, "rules": rules, "items": items}))
    })
    .await
}

/// An item's picture on disk (downloaded from the wiki the first time).
#[tauri::command]
async fn art(app: tauri::State<'_, App>, name: String) -> Out {
    let db = app.db.clone();
    let failed = std::mem::take(&mut *app.failed.0.lock().map_err(tools::err)?);
    let (out, failed) = tauri::async_runtime::spawn_blocking(move || {
        let f = art::Failed(std::sync::Mutex::new(failed));
        let out = tools::open(&db).and_then(|s| art::art(&s, &db, &f, &name));
        (out, f.0.into_inner().unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Ok(mut f) = app.failed.0.lock() {
        f.extend(failed);
    }
    out
}

/// A build's synergies: the links its tags make (no fights), and the
/// latest finished audit of it (an `audit_loadout` job Claude ran on this
/// saved build by name, or on the same build JSON).
#[tauri::command]
async fn synergies(app: tauri::State<'_, App>, name: Option<String>, build: Value) -> Out {
    read(app, move |s, _| {
        let links = wf_mcp::synergy::find(s, None, None, Some(&build), false, 100)?;
        let want = tools::build_arg(s, &build).ok();
        let audit = s
            .jobs(500)
            .map_err(tools::err)?
            .into_iter()
            .filter(|j| j.kind == "audit" && j.result.is_some())
            .find(|j| {
                let input = j.input.get("build").cloned().unwrap_or_default();
                let by_name = matches!((&input, &name), (Value::String(a), Some(n)) if a.eq_ignore_ascii_case(n));
                by_name || (want.is_some() && tools::build_arg(s, &input).ok() == want)
            })
            .map(|j| json!({"job": j.id, "finished_at": j.finished_at, "report": j.result}));
        Ok(json!({"links": links, "audit": audit}))
    })
    .await
}

/// A build's mods and arcanes as cards, with capacity and Forma.
#[tauri::command]
async fn mod_board(app: tauri::State<'_, App>, build: Value) -> Out {
    read(app, move |s, _| art::board(s, &build)).await
}

/// The palette's preview of a mod or arcane.
#[tauri::command]
async fn preview(app: tauri::State<'_, App>, name: String) -> Out {
    read(app, move |s, _| art::preview(s, &name)).await
}

/// Runs `f` on a blocking thread with the database open for writing.
async fn write<F>(app: tauri::State<'_, App>, f: F) -> Out
where
    F: FnOnce(&std::sync::Mutex<Store>, &Store, &Path) -> Out + Send + 'static,
{
    let db = app.db.clone();
    tauri::async_runtime::spawn_blocking(move || ledger::write(&db, |w, s| f(w, s, &db)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn mechanics(app: tauri::State<'_, App>) -> Out {
    read(app, |s, _| ledger::mechanics(s)).await
}

#[tauri::command]
async fn mechanic(app: tauri::State<'_, App>, id: String) -> Out {
    read(app, move |s, _| ledger::mechanic(s, &id)).await
}

/// Clears what tests and patch notes set on a rule.
#[tauri::command]
async fn reset_rule(app: tauri::State<'_, App>, id: String) -> Out {
    write(app, move |w, s, _| wf_mcp::calib::reset_rule(w, s, &id)).await
}

#[tauri::command]
async fn tests(app: tauri::State<'_, App>) -> Out {
    read(app, |s, _| ledger::tests(s)).await
}

#[tauri::command]
async fn test(app: tauri::State<'_, App>, id: i64) -> Out {
    read(app, move |s, _| ledger::test(s, id)).await
}

/// Plans a Simulacrum test for a rule (built-in setup) or a build. With a
/// scenario the plan simulates the fight and can read `fight.*` numbers
/// (`observe`: keys or prefixes) at the given realism. Runs no fights for a
/// hit-only plan.
#[tauri::command]
async fn plan_test(
    app: tauri::State<'_, App>,
    rule: Option<String>,
    build: Option<Value>,
    target: Option<Value>,
    scenario: Option<Value>,
    observe: Option<Vec<String>>,
    realism: Option<Value>,
) -> Out {
    write(app, move |w, s, _| {
        let observe = observe.unwrap_or_default().into_iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty());
        let req = wf_mcp::calib::PlanRequest {
            rule: rule.filter(|r| !r.trim().is_empty()),
            build,
            target,
            scenario: scenario.filter(|v| !v.is_null()),
            observe: observe.collect(),
            realism: realism.filter(|v| !v.is_null()),
        };
        wf_mcp::calib::plan_test(w, s, req)
    })
    .await
}

/// Plans a test of the damage a Warframe build takes from an enemy.
#[tauri::command]
async fn plan_incoming_test(app: tauri::State<'_, App>, build: Value, enemy: String, level: Option<f64>) -> Out {
    write(app, move |w, s, _| wf_mcp::calib::plan_incoming_test(w, s, &build, &enemy, level.unwrap_or(100.0), 3)).await
}

/// Records what was seen for a planned test; the engine judges it.
#[tauri::command]
async fn record_test(app: tauri::State<'_, App>, test: i64, observations: Value) -> Out {
    write(app, move |w, s, _| wf_mcp::calib::record_test(w, s, test, observations)).await
}

/// Realism values measured in the Simulacrum, by field.
#[tauri::command]
async fn measured(app: tauri::State<'_, App>) -> Out {
    read(app, |s, _| {
        let all = wf_calib::measured::all(s).map_err(tools::err)?;
        serde_json::to_value(all).map_err(tools::err)
    })
    .await
}

/// Stores (value and note) or forgets (`remove`) one measured realism value,
/// through the same code as the MCP `measured_values` tool.
#[tauri::command]
async fn measured_values(
    app: tauri::State<'_, App>,
    field: String,
    value: Option<Value>,
    note: Option<String>,
    test: Option<i64>,
    remove: Option<bool>,
) -> Out {
    write(app, move |w, s, _| {
        wf_mcp::calib::measured_values(w, s, Some(field), value, note, test, remove.unwrap_or(false))
    })
    .await
}

#[tauri::command]
async fn data(app: tauri::State<'_, App>) -> Out {
    read(app, ledger::data).await
}

#[tauri::command]
async fn conflicts(
    app: tauri::State<'_, App>,
    kind: Option<String>,
    field: Option<String>,
    limit: Option<usize>,
) -> Out {
    read(app, move |s, _| ledger::conflicts(s, kind, field, limit.unwrap_or(200).min(1000))).await
}

#[tauri::command]
async fn settings(app: tauri::State<'_, App>) -> Out {
    read(app, ledger::settings).await
}

/// Sets one setting (`realism`, `survival_target`, `scenario:<name>`); null resets it.
#[tauri::command]
async fn set_setting(app: tauri::State<'_, App>, key: String, value: Value) -> Out {
    write(app, move |w, _, _| ledger::set_setting(&*w.lock().map_err(tools::err)?, &key, value)).await
}

#[tauri::command]
async fn clear_art(app: tauri::State<'_, App>) -> Out {
    let db = app.db.clone();
    if let Ok(mut f) = app.failed.0.lock() {
        f.clear();
    }
    tauri::async_runtime::spawn_blocking(move || ledger::clear_art(&db)).await.map_err(|e| e.to_string())?
}

/// Opens a wiki page (a rule's source) in the default browser.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://wiki.warframe.com/") {
        return Err("only wiki.warframe.com links open from here".into());
    }
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).status();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(&url).status();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(&url).status();
    r.map(|_| ()).map_err(|e| e.to_string())
}

pub fn run() {
    let db = find_db();
    // Bring the schema up to date (settings), then load rule statuses from
    // recorded Simulacrum tests.
    let _ = Store::open(&db);
    if let Ok(s) = Store::open_read_only(&db) {
        let _ = wf_calib_overrides(&s);
    }
    tauri::Builder::default()
        .setup({
            let dir = art::dir(&db);
            move |app| {
                use tauri::Manager;
                let _ = std::fs::create_dir_all(&dir);
                app.asset_protocol_scope().allow_directory(&dir, true)?;
                Ok(())
            }
        })
        .manage(App { db, failed: art::Failed::default() })
        .invoke_handler(tauri::generate_handler![
            status,
            jobs,
            job,
            builds,
            build_detail,
            save_build,
            delete_build,
            rename_build,
            favorite_build,
            runs,
            run_report,
            compare,
            search,
            art,
            mod_board,
            synergies,
            preview,
            mechanics,
            mechanic,
            reset_rule,
            tests,
            test,
            plan_test,
            plan_incoming_test,
            record_test,
            measured,
            measured_values,
            data,
            conflicts,
            settings,
            set_setting,
            clear_art,
            open_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}

fn wf_calib_overrides(s: &Store) -> Result<usize, String> {
    wf_calib::load_overrides(s).map_err(tools::err)
}
