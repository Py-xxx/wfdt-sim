//! SQLite storage for imported game data.
//!
//! Two layers: the raw layer (`source_files`, `source_records`) keeps exactly
//! what each source delivered; the merged layer (`weapons`, `mods`,
//! `warframes`, ...) is replaced as a whole by [`Store::write_import`], in one
//! transaction, together with per-field provenance and conflicts.

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::Path;
use wf_core::{
    total_damage, AttackForm, Companion, Conflict, DataVersion, Enemy, EntityKind, FieldProvenance, ItemId, Mod,
    ReloadStyle, SourceKind, SourceRef, Warframe, Weapon,
};

const SCHEMA_VERSION: i32 = 8;
const SCHEMA_V1: &str = include_str!("schema.sql");
const SCHEMA_V2: &str = include_str!("schema_v2.sql");
const SCHEMA_V3: &str = include_str!("schema_v3.sql");
const SCHEMA_V4: &str = include_str!("schema_v4.sql");
const SCHEMA_V5: &str = include_str!("schema_v5.sql");
const SCHEMA_V6: &str = include_str!("schema_v6.sql");
const SCHEMA_V7: &str = include_str!("schema_v7.sql");
const SCHEMA_V8: &str = include_str!("schema_v8.sql");

pub mod app;
pub use app::{Job, JobStatus, PatchNote, RunRecord, SavedBuild, ScriptRecord, TestRecord};

pub const WIKI_ATTRIBUTION: &str = "Weapon, mod and Warframe data from the WARFRAME Wiki \
(wiki.warframe.com) data modules, by its contributors, licensed CC BY-SA. \
Values are merged with DE's Public Export; per-field sources are in field_provenance.";

/// One raw entry from a source document.
#[derive(Debug, Clone)]
pub struct SourceRecord {
    pub source: SourceRef,
    pub key: String,
    pub item_id: Option<ItemId>,
    pub raw: serde_json::Value,
}

/// Everything one import produces; written atomically.
#[derive(Debug, Default)]
pub struct ImportBatch {
    pub index_hash: String,
    pub manifest_hashes: BTreeMap<String, String>,
    pub wiki_revisions: BTreeMap<String, String>,
    pub weapons: Vec<Weapon>,
    pub mods: Vec<Mod>,
    pub warframes: Vec<Warframe>,
    pub enemies: Vec<Enemy>,
    pub companions: Vec<Companion>,
    pub provenance: Vec<FieldProvenance>,
    pub conflicts: Vec<Conflict>,
    pub source_records: Vec<SourceRecord>,
    /// (source, name, hash) rows to record as imported.
    pub sync_state: Vec<(SourceKind, String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Counts {
    pub weapons: i64,
    pub attacks: i64,
    pub mods: i64,
    pub warframes: i64,
    pub enemies: i64,
    pub companions: i64,
    pub conflicts: i64,
    pub provenance: i64,
}

pub struct Store {
    conn: Connection,
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        if let Some(dir) = path.as_ref().parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            }
        }
        let conn = Connection::open(path.as_ref()).with_context(|| format!("opening {}", path.as_ref().display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?)
    }

    /// Opens an existing database that this connection can never write to,
    /// for running SQL other people (or Claude) wrote.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Store> {
        use rusqlite::OpenFlags;
        let conn = Connection::open_with_flags(
            path.as_ref(),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI,
        )
        .with_context(|| format!("opening {} read-only", path.as_ref().display()))?;
        conn.pragma_update(None, "query_only", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let v: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if v != SCHEMA_VERSION {
            bail!(
                "database schema version {v}; this build expects {SCHEMA_VERSION} (open it once read-write to migrate)"
            );
        }
        Ok(Store { conn })
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let v: i32 = self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if v > SCHEMA_VERSION {
            bail!("database schema version {v} is newer than this build ({SCHEMA_VERSION})");
        }
        if v < 1 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V1)?;
            tx.execute(
                "INSERT INTO attribution(source, text, url) VALUES ('wiki', ?1, 'https://wiki.warframe.com')",
                params![WIKI_ATTRIBUTION],
            )?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if v < 2 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V2)?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if v < 3 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V3)?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        if v < 4 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V4)?;
            tx.pragma_update(None, "user_version", 4)?;
            tx.commit()?;
        }
        if v < 5 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V5)?;
            tx.pragma_update(None, "user_version", 5)?;
            tx.commit()?;
        }
        if v < 6 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V6)?;
            tx.pragma_update(None, "user_version", 6)?;
            tx.commit()?;
        }
        if v < 7 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V7)?;
            tx.pragma_update(None, "user_version", 7)?;
            tx.commit()?;
        }
        if v < 8 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(SCHEMA_V8)?;
            tx.pragma_update(None, "user_version", 8)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Raw connection for read-only queries (later: `query_data`).
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    // ---- sync state and cached source documents -------------------------

    pub fn sync_hash(&self, source: SourceKind, name: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT hash FROM sync_state WHERE source = ?1 AND name = ?2",
                params![source.as_str(), name],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Records one sync-state entry on its own (a parser version, say).
    pub fn set_sync_hash(&self, source: SourceKind, name: &str, hash: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sync_state(source, name, hash, updated_at) VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(source, name) DO UPDATE SET hash = excluded.hash, updated_at = excluded.updated_at",
            params![source.as_str(), name, hash],
        )?;
        Ok(())
    }

    pub fn sync_hashes(&self, source: SourceKind) -> Result<BTreeMap<String, String>> {
        let mut stmt = self.conn.prepare("SELECT name, hash FROM sync_state WHERE source = ?1")?;
        let rows = stmt.query_map(params![source.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn put_source_file(&self, source: SourceKind, name: &str, hash: &str, content: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO source_files(source, name, hash, content, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(source, name) DO UPDATE SET hash = excluded.hash, content = excluded.content,
             fetched_at = excluded.fetched_at",
            params![source.as_str(), name, hash, content, now()],
        )?;
        Ok(())
    }

    /// Cached document as (hash, content).
    pub fn source_file(&self, source: SourceKind, name: &str) -> Result<Option<(String, Vec<u8>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT hash, content FROM source_files WHERE source = ?1 AND name = ?2",
                params![source.as_str(), name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    // ---- writing an import ---------------------------------------------

    /// Replaces the merged layer with `batch` and records a new data version.
    pub fn write_import(&mut self, batch: &ImportBatch) -> Result<DataVersion> {
        let created_at = now();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO data_versions(created_at, index_hash, manifest_hashes, wiki_revisions)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                created_at,
                batch.index_hash,
                serde_json::to_string(&batch.manifest_hashes)?,
                serde_json::to_string(&batch.wiki_revisions)?
            ],
        )?;
        let dv = tx.last_insert_rowid();

        tx.execute_batch(
            "DELETE FROM attacks; DELETE FROM mod_stats; DELETE FROM weapons; DELETE FROM mods;
             DELETE FROM warframes; DELETE FROM enemies; DELETE FROM companions; DELETE FROM field_provenance; DELETE FROM conflicts;
             DELETE FROM source_records;",
        )?;

        {
            let mut w = tx.prepare(
                "INSERT INTO weapons(id, name, slot, class, trigger_type, magazine, reload_time, reload_style,
                 ammo_max, disposition, mastery, has_incarnon, data_version, record)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            )?;
            let mut a = tx.prepare(
                "INSERT INTO attacks(weapon_id, idx, name, form, shot_type, total_damage, damage, crit_chance,
                 crit_multiplier, status_chance, fire_rate, multishot)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            )?;
            for x in &batch.weapons {
                let reload_style = match &x.reload_style.value {
                    ReloadStyle::Normal => "normal",
                    ReloadStyle::ByRound => "by_round",
                    ReloadStyle::Regen { .. } => "regen",
                    ReloadStyle::Holster => "holster",
                };
                w.execute(params![
                    x.id.as_str(),
                    x.name,
                    x.slot.value.as_str(),
                    x.class.as_ref().map(|c| c.value.clone()),
                    x.trigger.as_ref().map(|t| t.value.as_str().to_string()),
                    x.magazine.as_ref().map(|v| v.value),
                    x.reload_time.as_ref().map(|v| v.value),
                    reload_style,
                    x.ammo_max.as_ref().map(|v| v.value),
                    x.disposition.as_ref().map(|v| v.value),
                    x.mastery.as_ref().map(|v| v.value),
                    x.has_incarnon(),
                    dv,
                    serde_json::to_string(x)?
                ])
                .with_context(|| format!("weapon {}", x.id))?;
                for at in &x.attacks {
                    a.execute(params![
                        x.id.as_str(),
                        at.index,
                        at.name,
                        match at.form {
                            AttackForm::Normal => "normal",
                            AttackForm::Incarnon => "incarnon",
                        },
                        at.shot_type.as_ref().map(|s| s.value.as_str().to_string()),
                        total_damage(&at.damage.value),
                        serde_json::to_string(&at.damage.value)?,
                        at.crit_chance.as_ref().map(|v| v.value),
                        at.crit_multiplier.as_ref().map(|v| v.value),
                        at.status_chance.as_ref().map(|v| v.value),
                        at.fire_rate.as_ref().map(|v| v.value),
                        at.multishot.as_ref().map(|v| v.value),
                    ])
                    .with_context(|| format!("attack {}#{}", x.id, at.index))?;
                }
            }

            let mut m = tx.prepare(
                "INSERT INTO mods(id, name, polarity, rarity, base_drain, max_rank, mod_type, compat_name,
                 conflict_group, set_id, is_exilus, is_augment, data_version, record)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            )?;
            let mut ms = tx.prepare(
                "INSERT INTO mod_stats(mod_id, rank, line, stat, value, percent, condition, raw)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )?;
            for x in &batch.mods {
                m.execute(params![
                    x.id.as_str(),
                    x.name,
                    x.polarity.value.as_str(),
                    x.rarity.value.as_str(),
                    x.base_drain.value,
                    x.max_rank.value,
                    x.mod_type,
                    x.compat_name,
                    x.conflict_group,
                    x.set.as_ref().map(|s| s.id.0.clone()),
                    x.is_exilus,
                    x.is_augment,
                    dv,
                    serde_json::to_string(x)?
                ])
                .with_context(|| format!("mod {}", x.id))?;
                for r in &x.ranks {
                    for (line, s) in r.stats.iter().enumerate() {
                        ms.execute(params![
                            x.id.as_str(),
                            r.rank,
                            line as i64,
                            serde_json::to_string(&s.stat)?,
                            s.value,
                            s.percent,
                            s.condition,
                            s.raw
                        ])?;
                    }
                }
            }

            let mut f = tx.prepare(
                "INSERT INTO warframes(id, name, kind, health, shield, armor, energy, sprint_speed, data_version, record)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )?;
            for x in &batch.warframes {
                f.execute(params![
                    x.id.as_str(),
                    x.name,
                    serde_json::to_value(x.kind)?.as_str().unwrap_or_default(),
                    x.health.value,
                    x.shield.value,
                    x.armor.value,
                    x.energy.value,
                    x.sprint_speed.as_ref().map(|v| v.value),
                    dv,
                    serde_json::to_string(x)?
                ])
                .with_context(|| format!("warframe {}", x.id))?;
            }

            let mut e = tx.prepare(
                "INSERT INTO enemies(id, name, faction, kind, base_level, health, shield, armor, data_version, record)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )?;
            for x in &batch.enemies {
                e.execute(params![
                    x.id.as_str(),
                    x.name,
                    x.faction,
                    x.kind,
                    x.base_level.value,
                    x.health.value,
                    x.shield.as_ref().map(|v| v.value),
                    x.armor.as_ref().map(|v| v.value),
                    dv,
                    serde_json::to_string(x)?
                ])
                .with_context(|| format!("enemy {}", x.id))?;
            }

            let mut c = tx.prepare(
                "INSERT INTO companions(id, name, kind, health, shield, armor, data_version, record)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )?;
            for x in &batch.companions {
                c.execute(params![
                    x.id.as_str(),
                    x.name,
                    x.kind.as_str(),
                    x.health.as_ref().map(|v| v.value),
                    x.shield.as_ref().map(|v| v.value),
                    x.armor.as_ref().map(|v| v.value),
                    dv,
                    serde_json::to_string(x)?
                ])
                .with_context(|| format!("companion {}", x.id))?;
            }

            let mut p = tx.prepare(
                "INSERT OR REPLACE INTO field_provenance(entity_id, entity_kind, field, source, locator, value_json)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )?;
            for x in &batch.provenance {
                p.execute(params![
                    x.entity.as_str(),
                    x.kind.as_str(),
                    x.field,
                    x.chosen.kind.as_str(),
                    x.chosen.locator,
                    serde_json::to_string(&x.value)?
                ])?;
            }

            let mut c = tx.prepare(
                "INSERT INTO conflicts(entity_id, entity_kind, field, resolution, values_json, data_version)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )?;
            for x in &batch.conflicts {
                c.execute(params![
                    x.entity.as_str(),
                    x.kind.as_str(),
                    x.field,
                    x.resolution.as_str(),
                    serde_json::to_string(&x.values)?,
                    dv
                ])?;
            }

            let mut r = tx.prepare(
                "INSERT OR REPLACE INTO source_records(source, document, key, item_id, raw_json)
                 VALUES (?1,?2,?3,?4,?5)",
            )?;
            for x in &batch.source_records {
                r.execute(params![
                    x.source.kind.as_str(),
                    x.source.locator,
                    x.key,
                    x.item_id.as_ref().map(|i| i.0.clone()),
                    serde_json::to_string(&x.raw)?
                ])?;
            }

            let mut s = tx.prepare(
                "INSERT INTO sync_state(source, name, hash, updated_at) VALUES (?1,?2,?3,?4)
                 ON CONFLICT(source, name) DO UPDATE SET hash = excluded.hash, updated_at = excluded.updated_at",
            )?;
            for (src, name, hash) in &batch.sync_state {
                s.execute(params![src.as_str(), name, hash, created_at])?;
            }
        }
        tx.commit()?;

        Ok(DataVersion {
            id: dv,
            created_at,
            index_hash: batch.index_hash.clone(),
            manifest_hashes: batch.manifest_hashes.clone(),
            wiki_revisions: batch.wiki_revisions.clone(),
        })
    }

    // ---- reading -----------------------------------------------------------

    pub fn latest_data_version(&self) -> Result<Option<DataVersion>> {
        self.conn
            .query_row(
                "SELECT id, created_at, index_hash, manifest_hashes, wiki_revisions
                 FROM data_versions ORDER BY id DESC LIMIT 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?
            .map(|(id, created_at, index_hash, mh, wr)| {
                Ok(DataVersion {
                    id,
                    created_at,
                    index_hash,
                    manifest_hashes: serde_json::from_str(&mh)?,
                    wiki_revisions: serde_json::from_str(&wr)?,
                })
            })
            .transpose()
    }

    fn records<T: DeserializeOwned>(&self, sql: &str, arg: &str) -> Result<Vec<T>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![arg], |r| r.get::<_, String>(0))?;
        rows.map(|s| Ok(serde_json::from_str(&s?)?)).collect()
    }

    pub fn weapon(&self, id: &ItemId) -> Result<Option<Weapon>> {
        Ok(self.records("SELECT record FROM weapons WHERE id = ?1", id.as_str())?.pop())
    }

    /// Case-insensitive exact name match (names are not unique).
    pub fn weapons_named(&self, name: &str) -> Result<Vec<Weapon>> {
        self.records("SELECT record FROM weapons WHERE name = ?1 COLLATE NOCASE ORDER BY id", name)
    }

    pub fn mod_by_id(&self, id: &ItemId) -> Result<Option<Mod>> {
        Ok(self.records("SELECT record FROM mods WHERE id = ?1", id.as_str())?.pop())
    }

    pub fn mods_named(&self, name: &str) -> Result<Vec<Mod>> {
        self.records("SELECT record FROM mods WHERE name = ?1 COLLATE NOCASE ORDER BY id", name)
    }

    /// Every mod of one export type (`SECONDARY`, `PRIMARY`, `MELEE`, ...).
    pub fn mods_of_type(&self, mod_type: &str) -> Result<Vec<Mod>> {
        self.records("SELECT record FROM mods WHERE mod_type = ?1 COLLATE NOCASE ORDER BY name, id", mod_type)
    }

    pub fn warframe(&self, id: &ItemId) -> Result<Option<Warframe>> {
        Ok(self.records("SELECT record FROM warframes WHERE id = ?1", id.as_str())?.pop())
    }

    pub fn all_warframes(&self) -> Result<Vec<Warframe>> {
        self.records("SELECT record FROM warframes WHERE ?1 = ?1 ORDER BY name", "")
    }

    pub fn warframes_named(&self, name: &str) -> Result<Vec<Warframe>> {
        self.records("SELECT record FROM warframes WHERE name = ?1 COLLATE NOCASE ORDER BY id", name)
    }

    pub fn enemy(&self, id: &ItemId) -> Result<Option<Enemy>> {
        Ok(self.records("SELECT record FROM enemies WHERE id = ?1", id.as_str())?.pop())
    }

    pub fn enemies_named(&self, name: &str) -> Result<Vec<Enemy>> {
        self.records("SELECT record FROM enemies WHERE name = ?1 COLLATE NOCASE ORDER BY id", name)
    }

    pub fn enemies_in_faction(&self, faction: &str) -> Result<Vec<Enemy>> {
        self.records("SELECT record FROM enemies WHERE faction = ?1 COLLATE NOCASE ORDER BY name", faction)
    }

    pub fn companion(&self, id: &ItemId) -> Result<Option<Companion>> {
        Ok(self.records("SELECT record FROM companions WHERE id = ?1", id.as_str())?.pop())
    }

    pub fn companions_named(&self, name: &str) -> Result<Vec<Companion>> {
        self.records("SELECT record FROM companions WHERE name = ?1 COLLATE NOCASE ORDER BY id", name)
    }

    pub fn all_companions(&self) -> Result<Vec<Companion>> {
        self.records("SELECT record FROM companions WHERE ?1 = ?1 ORDER BY name", "")
    }

    pub fn provenance(&self, id: &ItemId) -> Result<Vec<FieldProvenance>> {
        let mut stmt = self.conn.prepare(
            "SELECT entity_kind, field, source, locator, value_json FROM field_provenance
             WHERE entity_id = ?1 ORDER BY field",
        )?;
        let rows = stmt.query_map(params![id.as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        rows.map(|row| {
            let (kind, field, source, locator, value) = row?;
            Ok(FieldProvenance {
                entity: id.clone(),
                kind: parse_entity_kind(&kind)?,
                field,
                chosen: SourceRef::new(parse_source(&source)?, locator),
                value: serde_json::from_str(&value)?,
            })
        })
        .collect()
    }

    pub fn conflicts(&self, id: &ItemId) -> Result<Vec<Conflict>> {
        let mut stmt = self.conn.prepare(
            "SELECT entity_kind, field, resolution, values_json FROM conflicts WHERE entity_id = ?1 ORDER BY field",
        )?;
        let rows = stmt.query_map(params![id.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })?;
        rows.map(|row| {
            let (kind, field, res, values) = row?;
            Ok(Conflict {
                entity: id.clone(),
                kind: parse_entity_kind(&kind)?,
                field,
                values: serde_json::from_str(&values)?,
                resolution: parse_source(&res)?,
            })
        })
        .collect()
    }

    pub fn counts(&self) -> Result<Counts> {
        let q = |t: &str| -> Result<i64> {
            Ok(self.conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?)
        };
        Ok(Counts {
            weapons: q("weapons")?,
            attacks: q("attacks")?,
            mods: q("mods")?,
            warframes: q("warframes")?,
            enemies: q("enemies")?,
            companions: q("companions")?,
            conflicts: q("conflicts")?,
            provenance: q("field_provenance")?,
        })
    }
}

fn parse_source(s: &str) -> Result<SourceKind> {
    SourceKind::parse(s).with_context(|| format!("unknown source kind {s:?}"))
}

fn parse_entity_kind(s: &str) -> Result<EntityKind> {
    Ok(match s {
        "weapon" => EntityKind::Weapon,
        "mod" => EntityKind::Mod,
        "warframe" => EntityKind::Warframe,
        "enemy" => EntityKind::Enemy,
        "companion" => EntityKind::Companion,
        _ => bail!("unknown entity kind {s:?}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_core::*;

    fn s<T>(v: T) -> Sourced<T> {
        Sourced::new(v, SourceKind::PublicExport)
    }

    fn sample_weapon() -> Weapon {
        let mut dmg = DamageMap::new();
        dmg.insert(DamageType::Impact, 7.92);
        dmg.insert(DamageType::Puncture, 7.92);
        dmg.insert(DamageType::Slash, 8.16);
        Weapon {
            id: ItemId::new("/Lotus/Weapons/Tenno/Rifle/Rifle"),
            name: "Braton".into(),
            slot: s(WeaponSlot::Primary),
            mods_as: None,
            class: Some(Sourced::new("Rifle".into(), SourceKind::Wiki)),
            trigger: Some(s(TriggerType::Auto)),
            trigger_modes: vec![TriggerType::Auto],
            magazine: Some(s(45.0)),
            reload_time: Some(s(2.0)),
            reload_style: s(ReloadStyle::Normal),
            ammo_max: None,
            ammo_pickup: None,
            disposition: Some(s(1.2)),
            mastery: Some(s(0)),
            spool: None,
            polarities: s(vec![]),
            exilus_polarity: Some(Sourced::new(Polarity::Naramon, SourceKind::Wiki)),
            stance_polarity: None,
            compat_tags: s(vec!["ASSAULT_AMMO".into()]),
            traits: vec![],
            incarnon_charge_gain: None,
            attacks: vec![Attack {
                name: "Normal Attack".into(),
                index: 0,
                form: AttackForm::Normal,
                parent: None,
                trigger: None,
                shot_type: Some(Sourced::new(ShotType::HitScan, SourceKind::Wiki)),
                damage: s(dmg),
                crit_chance: Some(s(0.12)),
                crit_multiplier: Some(s(1.6)),
                status_chance: Some(s(0.06)),
                fire_rate: Some(s(8.75)),
                multishot: Some(s(1.0)),
                ammo_cost: None,
                burst: None,
                charge_time: None,
                falloff: None,
                punch_through: None,
                projectile_speed: None,
                range: None,
                forced_procs: vec![],
                extra_headshot_damage: None,
                explosion_delay: None,
                incarnon_charges: None,
                co: None,
                extra: Default::default(),
            }],
            extra: Default::default(),
        }
    }

    #[test]
    fn weapon_round_trips_and_import_replaces() {
        let mut store = Store::open_in_memory().unwrap();
        let w = sample_weapon();
        let batch = ImportBatch {
            index_hash: "h1".into(),
            weapons: vec![w.clone()],
            provenance: vec![FieldProvenance {
                entity: w.id.clone(),
                kind: EntityKind::Weapon,
                field: "magazine".into(),
                chosen: SourceRef::new(SourceKind::PublicExport, "ExportWeapons_en.json!00_x"),
                value: serde_json::json!(45.0),
            }],
            sync_state: vec![(SourceKind::PublicExport, "ExportWeapons_en.json".into(), "00_x".into())],
            ..Default::default()
        };
        let dv = store.write_import(&batch).unwrap();
        assert_eq!(dv.id, 1);
        assert_eq!(store.weapon(&w.id).unwrap().unwrap(), w);
        assert_eq!(store.weapons_named("braton").unwrap().len(), 1);
        assert_eq!(store.provenance(&w.id).unwrap()[0].chosen.locator, "ExportWeapons_en.json!00_x");
        assert_eq!(
            store.sync_hash(SourceKind::PublicExport, "ExportWeapons_en.json").unwrap().as_deref(),
            Some("00_x")
        );

        // A second import replaces the merged layer instead of appending.
        let dv2 = store.write_import(&batch).unwrap();
        assert_eq!(dv2.id, 2);
        let c = store.counts().unwrap();
        assert_eq!((c.weapons, c.attacks, c.provenance), (1, 1, 1));
        assert_eq!(store.latest_data_version().unwrap().unwrap().id, 2);
    }

    #[test]
    fn reopening_a_file_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/wf.db");
        {
            let store = Store::open(&path).unwrap();
            store.put_source_file(SourceKind::Wiki, "Module:Mods/data", "123", b"return {}").unwrap();
        }
        let store = Store::open(&path).unwrap();
        let (hash, content) = store.source_file(SourceKind::Wiki, "Module:Mods/data").unwrap().unwrap();
        assert_eq!((hash.as_str(), content.as_slice()), ("123", b"return {}".as_slice()));
    }
}
