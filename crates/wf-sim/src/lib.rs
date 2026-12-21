//! The combat simulator (Milestone 3): a build fires at real, level-scaled
//! enemies event by event, many times with random rolls, and the results
//! come back as medians with a 10–90% range.
//!
//! Damage per hit comes from the hit calculator (`wf_engine::calculate`),
//! re-run whenever the target's state or the build's triggered stacks
//! change. Every rule used, from both layers, is listed in the report.

pub mod fight;
pub mod links;
pub mod profile;
pub mod report;
pub mod rng;
pub mod scaling;
pub mod scenario;

pub use fight::{RunResult, TraceLine};
pub use report::{SimReport, Spread};
pub use scenario::{Preset, Realism, RealismInput, Scenario, ScenarioKind, Spawn};

use fight::{Run, Setup, Template, TrackerSpec, Trigger};
use rayon::prelude::*;
use wf_core::{AttackForm, Enemy};
use wf_engine::rules::RulesUsed;
use wf_engine::{condition, resolve, Build, Catalog, Resolved};

/// Looks up enemies by name.
pub trait EnemyCatalog {
    fn enemies(&self, name: &str) -> Vec<Enemy>;
}

#[derive(Debug, Clone)]
pub struct SimOptions {
    pub runs: u32,
    pub seed: u64,
    /// Seconds of run 0 to keep as an event log.
    pub trace_seconds: f64,
    pub realism: Realism,
}

impl Default for SimOptions {
    fn default() -> Self {
        SimOptions { runs: 200, seed: 1, trace_seconds: 0.0, realism: Realism::default() }
    }
}

/// Resolves the build and enemies, then simulates.
pub fn simulate(
    catalog: &dyn Catalog,
    enemies: &dyn EnemyCatalog,
    build: &Build,
    scenario: &Scenario,
    opts: &SimOptions,
) -> Result<SimReport, String> {
    let resolved = resolve(catalog, build)?;
    let mut notes = resolved.notes.clone();
    let (units, unit_notes) = lookup_units(enemies, scenario)?;
    notes.extend(unit_notes);
    let mut report = simulate_resolved(&resolved, build, &units, scenario, opts)?;
    report.notes.splice(0..0, notes);
    Ok(report)
}

/// The scenario's enemies, one per spawn entry, with notes on ambiguous names.
pub fn lookup_units(enemies: &dyn EnemyCatalog, scenario: &Scenario) -> Result<(Vec<Enemy>, Vec<String>), String> {
    let (mut units, mut notes) = (Vec::new(), Vec::new());
    for s in &scenario.enemies {
        let mut found = enemies.enemies(&s.unit);
        if found.is_empty() {
            return Err(format!("no enemy named {:?}", s.unit));
        }
        if found.len() > 1 {
            notes.push(format!("{} enemies named {:?}; using {}", found.len(), s.unit, found[0].id));
        }
        units.push(found.remove(0));
    }
    Ok((units, notes))
}

/// Simulates with the weapon, mods and enemies already looked up; `units`
/// matches `scenario.enemies` one to one.
pub fn simulate_resolved(
    resolved: &Resolved,
    build: &Build,
    units: &[Enemy],
    scenario: &Scenario,
    opts: &SimOptions,
) -> Result<SimReport, String> {
    if scenario.enemies.is_empty() || units.len() != scenario.enemies.len() {
        return Err("the scenario needs at least one enemy, each found in the data".into());
    }
    let mut rules = RulesUsed::default();
    let mut notes = Vec::new();
    let templates: Vec<Template> = scenario
        .enemies
        .iter()
        .zip(units)
        .map(|(s, e)| {
            let kind = e.kind.as_deref().unwrap_or("").to_ascii_lowercase();
            Template {
                scaled: scaling::scale(e, scenario.level, s.eximus, scenario.steel_path, &mut rules),
                melee: kind.contains("melee"),
                boss: kind.contains("boss"),
                count: s.count.max(1),
            }
        })
        .collect();

    let weapon = resolved.weapon.clone();
    let main_attack = resolved.attack_index;
    let normal_attack = if build.incarnon {
        let n = weapon.attacks.iter().position(|a| a.form == AttackForm::Normal);
        if n.is_none() {
            notes.push("no normal-form attack to fall back on; Incarnon form only".into());
        }
        n
    } else {
        None
    };
    let (children, link_notes) = links::children(&weapon);
    // Only links that matter for this fight: from an attack the player uses.
    let used: Vec<usize> = [Some(main_attack), normal_attack].into_iter().flatten().collect();
    for &p in &used {
        for &c in children.get(&p).into_iter().flatten() {
            if weapon.attacks[c].parent.is_none() {
                rules.add("sim.aoe_parent_inferred");
                let a = &weapon.attacks[c].name;
                notes.extend(link_notes.iter().filter(|n| n.contains(&format!("\"{a}\" follows"))).cloned());
            }
        }
    }

    // Mods whose stacks the fight drives.
    let mut trackers = Vec::new();
    let mut aiming_mods = Vec::new();
    for m in &resolved.mods {
        let mut tracked = false;
        for s in &m.stats {
            let c = condition::parse(s);
            let Some(trig) = c.trigger.as_deref() else {
                continue;
            };
            if trig.eq_ignore_ascii_case("When Aiming") {
                if !aiming_mods.contains(&m.name) {
                    aiming_mods.push(m.name.clone());
                }
                continue;
            }
            if tracked {
                continue;
            }
            match Trigger::parse(trig) {
                Some(t) => {
                    tracked = true;
                    trackers.push(TrackerSpec {
                        mod_name: m.name.clone(),
                        trigger: t,
                        duration: c.duration,
                        max_stacks: if c.reset_after_big_crits.is_some() {
                            u32::MAX
                        } else {
                            c.max_stacks.unwrap_or(1)
                        },
                        chance: c.chance.unwrap_or(1.0),
                        reset_after_big_crits: c.reset_after_big_crits,
                    });
                }
                None => {
                    let fixed = build.stacks.iter().find(|(k, _)| k.eq_ignore_ascii_case(&m.name));
                    notes.push(format!(
                        "{}: trigger {trig:?} is not simulated; using {} fixed stack(s) from the build",
                        m.name,
                        fixed.map(|(_, v)| *v).unwrap_or(0.0)
                    ));
                }
            }
        }
    }
    if !build.stacks.is_empty() && !trackers.is_empty() {
        notes.push("stacks given in the build are ignored for mods the fight drives".into());
    }

    // The Warframe: Ability Strength from its mods, and the casts it times.
    let mut build = build.clone();
    let frame = match &resolved.frame {
        Some(rf) => {
            build = wf_engine::frame::with_frame(&build, rf, |_| false);
            for id in &resolved.frame_rules {
                rules.add(id);
            }
            let weapon_channel = rf.outcomes.iter().zip(&rf.casts).position(|(o, c)| {
                c.mode == wf_engine::CastMode::Channel
                    && o.exalted_weapon.as_deref().is_some_and(|w| {
                        // "Regulators" also covers Mesa Prime's "Regulators Prime".
                        let (w, n) = (w.to_ascii_lowercase(), weapon.name.to_ascii_lowercase());
                        n == w || n.starts_with(&format!("{w} "))
                    })
            });
            let lname = weapon.name.to_ascii_lowercase();
            if (lname.starts_with("regulators") || lname.starts_with("dex pixia")) && weapon_channel.is_none() {
                {
                    notes.push(format!(
                        "{} needs its channelled ability on; add it to the frame's casts with mode \"channel\" to time energy",
                        weapon.name
                    ));
                }
            }
            if !rf.outcomes.is_empty() {
                rules.add("realism.energy_income");
            }
            Some(fight::SimFrame { resolved: rf.clone(), income: opts.realism.energy_per_s, weapon_channel })
        }
        None => None,
    };
    let build = &build;

    let setup = Setup {
        weapon,
        mods: resolved.mods.clone(),
        build: build.clone(),
        templates: templates.clone(),
        scenario: scenario.clone(),
        realism: opts.realism.clone(),
        main_attack,
        normal_attack,
        children,
        trackers,
        peacemaker: wf_engine::exalted::scaling(&resolved.weapon) == wf_engine::exalted::StrengthScaling::Peacemaker,
        aiming_mods,
        frame,
    };
    let n = opts.runs.max(1);
    let results: Vec<RunResult> = (0..n)
        .into_par_iter()
        .map(|i| {
            let trace = if i == 0 { opts.trace_seconds } else { -1.0 };
            Run::new(&setup, opts.seed.wrapping_add(u64::from(i)), trace).run()
        })
        .collect();
    let mut report = report::aggregate(
        &results,
        (
            setup.weapon.name.clone(),
            setup.weapon.attacks[main_attack].name.clone(),
            scenario.clone(),
            opts.realism.clone(),
            opts.seed,
            templates.into_iter().map(|t| t.scaled).collect(),
        ),
        notes,
    );
    let ids: std::collections::BTreeSet<&'static str> = report.rules.used.iter().copied().chain(rules.ids()).collect();
    report.rules = wf_engine::rules::report_for(ids, &setup.build.assume);
    Ok(report)
}
