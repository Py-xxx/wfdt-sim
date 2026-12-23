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

pub use fight::{Aim, Gun, RunCompanion, RunIncoming, RunResult, TraceLine};
pub use report::{SimReport, Spread};
pub use scenario::{Preset, Realism, RealismInput, Scenario, ScenarioKind, Spawn};

use fight::{PlayerDefense, Run, Setup, Template, TrackerSpec, Trigger};
use rayon::prelude::*;
use wf_core::{AttackForm, DamageType, Enemy, Weapon};
use wf_engine::rules::RulesUsed;
use wf_engine::{condition, resolve, Build, Catalog, Resolved};

/// Looks up enemies by name.
pub trait EnemyCatalog {
    fn enemies(&self, name: &str) -> Vec<Enemy>;
    /// The weapon an enemy carries, by the name the enemy data gives
    /// (for its fire rate, magazine and reload).
    fn enemy_weapon(&self, _name: &str) -> Option<Weapon> {
        None
    }
}

/// An enemy in a scenario, with the weapon whose timing it fires at.
#[derive(Debug, Clone)]
pub struct Foe {
    pub enemy: Enemy,
    pub weapon: Option<Weapon>,
}

impl From<Enemy> for Foe {
    fn from(enemy: Enemy) -> Foe {
        Foe { enemy, weapon: None }
    }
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
pub fn lookup_units(enemies: &dyn EnemyCatalog, scenario: &Scenario) -> Result<(Vec<Foe>, Vec<String>), String> {
    let (mut units, mut notes) = (Vec::new(), Vec::new());
    for s in &scenario.enemies {
        let mut found = enemies.enemies(&s.unit);
        if found.is_empty() {
            return Err(format!("no enemy named {:?}", s.unit));
        }
        if found.len() > 1 {
            notes.push(format!("{} enemies named {:?}; using {}", found.len(), s.unit, found[0].id));
        }
        let enemy = found.remove(0);
        let weapon = enemy.weapons.iter().find_map(|w| enemies.enemy_weapon(w));
        units.push(Foe { enemy, weapon });
    }
    Ok((units, notes))
}

/// The attack an enemy uses on the player, scaled to the scenario level.
pub fn enemy_gun(foe: &Foe, level: f64, melee: bool) -> Option<Gun> {
    let e = &foe.enemy;
    let is_melee = |n: &str| n.to_ascii_lowercase().contains("melee");
    let attack = if melee {
        e.attacks.iter().find(|a| is_melee(&a.name)).or(e.attacks.first())
    } else {
        e.attacks.iter().find(|a| !is_melee(&a.name)).or(e.attacks.first())
    }?;
    let mult = scaling::damage_multiplier(&e.faction, level - e.base_level.value);
    let toxin = attack.damage.get(&DamageType::Toxin).copied().unwrap_or(0.0) * mult;
    let other = attack.damage.values().sum::<f64>() * mult - toxin;
    if other + toxin <= 0.0 {
        return None;
    }
    let pellets = attack.multishot.unwrap_or(1.0).round().max(1.0) as u32;
    let melee = melee || is_melee(&attack.name);
    let (interval, magazine, reload, weapon) = match (&foe.weapon, melee) {
        (Some(w), false) => {
            let rate = w.attacks.first().and_then(|a| a.fire_rate.as_ref()).map(|f| f.value).filter(|r| *r > 0.0);
            let mag = w.magazine.as_ref().map(|m| m.value.round() as u32).filter(|m| *m > 0);
            let reload = w.reload_time.as_ref().map(|r| r.value).unwrap_or(0.0);
            (1.0 / rate.unwrap_or(1.0), mag, reload, Some(w.name.clone()))
        }
        _ => (1.0, None, 0.0, None),
    };
    let kind = e.kind.as_deref().unwrap_or("").to_ascii_lowercase();
    let aim = fight::Aim::of(foe.weapon.as_ref(), &kind, melee);
    // Heavies fire until the magazine is empty (`enemy.heavy_sustained`);
    // others in bursts (`enemy.burst_fire`).
    let burst = match (aim, attack.burst_count) {
        (fight::Aim::Heavy, _) => 0,
        (_, Some(b)) if b >= 1.0 => b.round() as u32,
        _ => fight::enemy_ai::DEFAULT_BURST,
    };
    let spool = foe.weapon.as_ref().and_then(|w| w.spool.as_ref()).map(|s| s.value).filter(|s| *s > 0.0);
    let procs = attack.damage.iter().map(|(t, d)| (t.clone(), *d)).filter(|(_, d)| *d > 0.0).collect();
    Some(Gun {
        attack: attack.name.clone(),
        weapon,
        other,
        toxin,
        pellets,
        interval,
        magazine,
        reload,
        melee,
        aim,
        burst,
        spool: if melee { None } else { spool },
        status_chance: attack.status_chance.unwrap_or(0.0).max(0.0),
        procs,
    })
}

/// Simulates with the weapon, mods and enemies already looked up; `units`
/// matches `scenario.enemies` one to one.
pub fn simulate_resolved(
    resolved: &Resolved,
    build: &Build,
    units: &[Foe],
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
        .map(|(s, foe)| {
            let e = &foe.enemy;
            let kind = e.kind.as_deref().unwrap_or("").to_ascii_lowercase();
            if !scaling::faction_listed(&e.faction) {
                rules.add("enemy.faction_fallback");
            }
            let melee = kind.contains("melee");
            Template {
                scaled: scaling::scale(e, scenario.level, s.eximus, scenario.steel_path, &mut rules),
                melee,
                boss: kind.contains("boss"),
                eximus: s.eximus,
                count: s.count.max(1),
                gun: enemy_gun(foe, scenario.level, melee),
            }
        })
        .collect();

    let weapon = resolved.weapon.clone();
    let (mut weapons, any_mods) = gather_weapons(resolved, build, &mut notes, &mut rules)?;
    // Only links that matter for this fight: from an attack the player uses.
    for w in &weapons {
        let (_, link_notes) = links::children(&w.weapon);
        let used: Vec<usize> = [Some(w.main_attack), w.normal_attack].into_iter().flatten().collect();
        for &p in &used {
            for &c in w.children.get(&p).into_iter().flatten() {
                if w.weapon.attacks[c].parent.is_none() {
                    rules.add("sim.aoe_parent_inferred");
                    let a = &w.weapon.attacks[c].name;
                    notes.extend(link_notes.iter().filter(|n| n.contains(&format!("\"{a}\" follows"))).cloned());
                }
            }
        }
    }
    if let (Some(rf), true) = (&resolved.frame, weapons.len() > 1) {
        // On Equip lines (Vigorous Swap) act on guns.
        for w in weapons.iter_mut().filter(|w| !w.melee() && !w.carried) {
            w.mods.extend(rf.weapon_lines.iter().cloned());
        }
    }
    let (combo_bonus, combo_pct) = combo_bonus(&weapons, &any_mods, &mut notes);
    let initial_combo = initial_combo(&weapons, &mut notes);
    let rotation = rotation(build, &weapons, &mut rules)?;

    // Mods whose stacks the fight drives.
    let mut trackers: Vec<TrackerSpec> = Vec::new();
    let frame_lines: Vec<String> =
        resolved.frame.iter().flat_map(|rf| rf.weapon_lines.iter().map(|m| m.name.clone())).collect();
    for (wi, w) in weapons.iter_mut().enumerate() {
        if w.carried {
            continue;
        }
        for m in &w.mods {
            let any = any_mods.contains(&m.name) || frame_lines.contains(&m.name);
            let mut tracked = false;
            for st in &m.stats {
                let c = condition::parse(st);
                let Some(trig) = c.trigger.as_deref() else {
                    continue;
                };
                if trig.eq_ignore_ascii_case("When Aiming") {
                    if !w.aiming_mods.contains(&m.name) {
                        w.aiming_mods.push(m.name.clone());
                    }
                    continue;
                }
                if tracked {
                    continue;
                }
                match Trigger::parse(trig) {
                    Some(t) => {
                        tracked = true;
                        if any {
                            if let Some(spec) = trackers.iter_mut().find(|x| x.any_weapon && x.mod_name == m.name) {
                                spec.owners.push(wi);
                                continue;
                            }
                        }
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
                            owners: vec![wi],
                            any_weapon: any,
                            decay_one: DECAY_ONE.iter().any(|n| n.eq_ignore_ascii_case(&m.name)),
                        });
                    }
                    None => {
                        let fixed = w.build.stacks.iter().find(|(k, _)| k.eq_ignore_ascii_case(&m.name));
                        notes.push(format!(
                            "{}: trigger {trig:?} is not simulated; using {} fixed stack(s) from the build",
                            m.name,
                            fixed.map(|(_, v)| *v).unwrap_or(0.0)
                        ));
                    }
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
            let weapon_cast = rf.outcomes.iter().position(|o| {
                o.weapon_attack.is_some()
                    && o.exalted_weapon.as_deref().is_some_and(|w| weapon_is_named(&weapon.name, w))
            });
            let lname = weapon.name.to_ascii_lowercase();
            if lname.starts_with("whipclaw") && weapon_cast.is_none() {
                notes.push(format!(
                    "{} attacks are casts: add Whipclaw to the frame's casts to pay energy for them",
                    weapon.name
                ));
            }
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
                rules.add("frame.energy_regen");
                if opts.realism.energy_per_s <= 0.0 {
                    rules.add("realism.no_orbs_simulacrum");
                }
            }
            Some(fight::SimFrame {
                resolved: rf.clone(),
                income: opts.realism.energy_per_s,
                weapon_channel,
                weapon_cast,
            })
        }
        None => None,
    };
    let build = &build;

    // Enemies attack a player with a Warframe, unless the scenario says not.
    let attack = scenario.enemies_attack.unwrap_or(resolved.frame.is_some());
    let defense = match (&resolved.frame, attack) {
        (Some(rf), true) if scenario.kind != ScenarioKind::Dummy => {
            rules.add("enemy.attack_data");
            for (t, foe) in templates.iter().zip(units) {
                match &t.gun {
                    None => notes.push(format!("{}: no attack in the enemy data; it does not attack", t.scaled.name)),
                    Some(g) if !g.melee && g.weapon.is_none() => notes.push(format!(
                        "{}: weapon {} not found; firing once a second",
                        t.scaled.name,
                        if foe.enemy.weapons.is_empty() {
                            "not listed".to_string()
                        } else {
                            foe.enemy.weapons.join(", ")
                        }
                    )),
                    _ => {}
                }
            }
            notes.push("shield recharge mods and arcanes are not read; shields recharge at the base rate".into());
            Some(PlayerDefense { health: rf.stats.health, shield: rf.stats.shield, armor: rf.stats.armor })
        }
        (None, true) if scenario.enemies_attack == Some(true) => {
            return Err("enemies_attack needs a Warframe in the build (its health, shields and armor)".into());
        }
        _ => None,
    };

    // The frame's Ability Strength reaches every weapon's build.
    if let Some(rf) = &resolved.frame {
        for w in weapons.iter_mut().skip(1) {
            w.build = wf_engine::frame::with_frame(&w.build, rf, |_| false);
        }
    }
    weapons[0].build = build.clone();
    let main_attack = weapons[0].main_attack;
    let setup = Setup {
        weapons,
        rotation,
        combo_bonus,
        combo_pct,
        initial_combo,
        build: build.clone(),
        templates: templates.clone(),
        scenario: scenario.clone(),
        realism: opts.realism.clone(),
        trackers,
        frame,
        defense,
        companion: resolved.companion.as_ref().map(|rc| {
            let (sim, pet_notes, pet_rules) = companion_setup(rc, build, resolved.frame.as_ref());
            notes.extend(pet_notes);
            for id in pet_rules {
                rules.add(id);
            }
            sim
        }),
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
            setup.weapons[0].weapon.name.clone(),
            setup.weapons[0].weapon.attacks[main_attack].name.clone(),
            scenario.clone(),
            opts.realism.clone(),
            opts.seed,
            templates.iter().map(|t| t.scaled.clone()).collect(),
        ),
        notes,
    );
    if let Some(d) = &setup.defense {
        let attackers =
            setup.templates.iter().filter_map(|t| t.gun.clone().map(|g| (t.scaled.name.clone(), g))).collect();
        report.incoming = report::incoming(&results, &attackers);
        report.survival = Some(report::survival(&results, d, attackers));
    }
    let ids: std::collections::BTreeSet<&'static str> = report.rules.used.iter().copied().chain(rules.ids()).collect();
    report.rules = wf_engine::rules::report_for(ids, &setup.build.assume);
    Ok(report)
}

/// Mods whose stacks go one at a time (`mods.decay_one_stack`).
const DECAY_ONE: [&str; 2] = ["Primary Dexterity", "Secondary Dexterity"];

/// The weapon's slot for kill triggers and swap times.
fn slot_name(w: &Weapon) -> &'static str {
    match resolve::mod_slot(w) {
        wf_core::WeaponSlot::Primary => "primary",
        wf_core::WeaponSlot::Secondary => "secondary",
        wf_core::WeaponSlot::Melee => "melee",
        wf_core::WeaponSlot::ArchGun => "archgun",
        _ => "other",
    }
}

fn extra_num(w: &Weapon, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| w.extra.get(*k).and_then(|v| v.as_f64()))
}

fn sim_weapon(
    role: &str,
    weapon: &Weapon,
    attack: usize,
    mods: &[wf_engine::calc::ResolvedMod],
    build: &Build,
    notes: &mut Vec<String>,
) -> fight::SimWeapon {
    let normal_attack = if build.incarnon {
        let n = weapon.attacks.iter().position(|a| a.form == AttackForm::Normal);
        if n.is_none() {
            notes.push(format!("{}: no normal-form attack to fall back on; Incarnon form only", weapon.name));
        }
        n
    } else {
        None
    };
    let slot = slot_name(weapon);
    let melee = slot == "melee";
    // Range mods add flat metres (`melee.range_mods`).
    let reach_bonus: f64 = if melee {
        mods.iter()
            .flat_map(|m| &m.stats)
            .filter(|st| st.stat == wf_core::Stat::Range && st.condition.is_none())
            .map(|st| st.value)
            .sum()
    } else {
        0.0
    };
    let base_reach = extra_num(weapon, &["export.range", "wiki.MeleeRange"]).unwrap_or(2.5);
    let mut weapon = weapon.clone();
    let heavy = match build.heavy_at {
        Some(at) if melee => sim_heavy(&mut weapon, attack, mods, at, notes),
        Some(_) => {
            notes.push(format!("{}: heavy_at is for melee weapons; ignored", weapon.name));
            None
        }
        None => None,
    };
    let weapon = &weapon;
    fight::SimWeapon {
        role: role.to_string(),
        slot: slot.to_string(),
        weapon: weapon.clone(),
        mods: mods.to_vec(),
        build: build.clone(),
        main_attack: attack,
        normal_attack,
        children: links::children(weapon).0,
        peacemaker: wf_engine::exalted::scaling(weapon) == wf_engine::exalted::StrengthScaling::Peacemaker,
        aiming_mods: Vec::new(),
        carried: role == "archgun",
        reach: if melee { (base_reach + reach_bonus).max(0.0) } else { 0.0 },
        reach_bonus,
        follow_through: if melee {
            extra_num(weapon, &["wiki.FollowThrough", "export.followThrough"]).filter(|v| *v > 0.0)
        } else {
            None
        },
        sweep_radius: extra_num(weapon, &["wiki.SweepRadius"]).unwrap_or(0.25),
        combo_base: extra_num(weapon, &["export.comboDuration", "wiki.ComboDur"]).unwrap_or(5.0),
        heavy,
    }
}

/// The build's own weapon, then the loadout's, with effects worded for
/// another slot moved to that slot's weapon (`mods.other_slot`) and
/// Warframe arcanes on every weapon. Also returns the names of mods that
/// any weapon triggers (Warframe arcanes).
fn gather_weapons(
    resolved: &Resolved,
    build: &Build,
    notes: &mut Vec<String>,
    rules: &mut RulesUsed,
) -> Result<(Vec<fight::SimWeapon>, Vec<String>), String> {
    let mut weapons = vec![sim_weapon("main", &resolved.weapon, resolved.attack_index, &resolved.mods, build, notes)];
    let main_slot = weapons[0].slot.clone();
    for lw in &resolved.loadout {
        if lw.role == main_slot {
            notes.push(format!(
                "loadout {}: the build's own weapon takes that slot; {} is left out",
                lw.role, lw.weapon.name
            ));
            continue;
        }
        weapons.push(sim_weapon(&lw.role, &lw.weapon, lw.attack_index, &lw.mods, &lw.build, notes));
    }
    let frame_arcanes: Vec<wf_engine::calc::ResolvedMod> = resolved.mods[resolved.mod_count..]
        .iter()
        .zip(&resolved.arcane_on)
        .filter(|(_, on)| on.eq_ignore_ascii_case("warframe"))
        .map(|(m, _)| m.clone())
        .collect();
    let any: Vec<String> = frame_arcanes.iter().map(|m| m.name.clone()).collect();
    if weapons.len() == 1 {
        return Ok((weapons, any));
    }
    for w in weapons.iter_mut().skip(1).filter(|w| !w.carried) {
        w.mods.extend(frame_arcanes.iter().cloned());
    }
    // Effects for another slot ("for Secondary Weapons", "to Pistols").
    let mut moved: Vec<(usize, wf_engine::calc::ResolvedMod)> = Vec::new();
    for (i, w) in weapons.iter().enumerate() {
        for m in &w.mods {
            if any.contains(&m.name) {
                continue;
            }
            for st in &m.stats {
                let Some(kind) = condition::parse(st).applies_to else { continue };
                if resolve::weapon_is(&w.weapon, &kind) {
                    continue;
                }
                for (j, o) in weapons.iter().enumerate() {
                    if j != i && !o.carried && resolve::weapon_is(&o.weapon, &kind) {
                        rules.add("mods.other_slot");
                        moved.push((
                            j,
                            wf_engine::calc::ResolvedMod {
                                name: m.name.clone(),
                                rank: m.rank,
                                stats: vec![st.clone()],
                            },
                        ));
                    }
                }
            }
        }
    }
    for (j, m) in moved {
        notes.push(format!("{}: \"{}\" acts on {}", m.name, m.stats[0].raw.trim(), weapons[j].weapon.name));
        weapons[j].mods.push(m);
    }
    Ok((weapons, any))
}

/// Combo Duration from every weapon's mods and arcanes, an arch-gun's
/// included (`melee.combo_duration_any_slot`). Lines under a trigger are
/// left out (Primary Dexterity lists its +7.5 s twice). Warframe arcanes
/// (copied onto every weapon) count once.
/// Returns flat seconds and the percent bonus (Corrupt Charge's -50%,
/// `melee.combo_duration_percent`).
fn combo_bonus(weapons: &[fight::SimWeapon], shared: &[String], notes: &mut Vec<String>) -> (f64, f64) {
    let (mut total, mut pct) = (0.0, 0.0);
    for (i, w) in weapons.iter().enumerate() {
        for m in w.mods.iter().filter(|m| i == 0 || !shared.contains(&m.name)) {
            for st in &m.stats {
                if st.stat == wf_core::Stat::ComboDuration && st.condition.is_none() {
                    if st.percent {
                        pct += st.value;
                    } else {
                        total += st.value;
                    }
                }
            }
        }
    }
    if weapons.iter().any(|w| w.melee()) {
        if total != 0.0 {
            notes.push(format!("combo duration bonus: {total:+.1} s from all weapons"));
        }
        if pct != 0.0 {
            notes.push(format!("combo duration: {:+.0}%", pct * 100.0));
        }
    }
    (total, pct)
}

/// Sum of a melee weapon's unconditional lines for `stat`.
fn melee_stat(mods: &[wf_engine::calc::ResolvedMod], stat: wf_core::Stat) -> f64 {
    // + 0.0: an empty f64 sum is -0.0.
    mods.iter()
        .flat_map(|m| &m.stats)
        .filter(|st| st.stat == stat && st.condition.is_none())
        .map(|st| st.value)
        .sum::<f64>()
        + 0.0
}

/// The held melee weapon's Initial Combo (`melee.initial_combo`).
fn initial_combo(weapons: &[fight::SimWeapon], notes: &mut Vec<String>) -> u32 {
    let Some(w) = weapons.iter().find(|w| w.melee() && !w.carried) else { return 0 };
    let n = melee_stat(&w.mods, wf_core::Stat::InitialCombo).max(0.0).floor() as u32;
    if n > 0 {
        notes.push(format!("{}: initial combo {n}", w.weapon.name));
    }
    n
}

/// Share of a heavy attack's damage with a forced Slash proc, by weapon
/// type: the Bleed parts of the first heavy attack in the wiki's table
/// (`melee.heavy_forced_slash`).
fn heavy_slash_share(class: &str) -> f64 {
    match class {
        "Claws" | "Dual Daggers" | "Nikana" | "Rapier" | "Scythe" | "Tonfa" | "Two-Handed Nikana" | "Warfan"
        | "Whip" => 1.0,
        "Assault Saw" | "Dagger" => 0.5,
        "Heavy Scythe" => 1.0 / 3.0,
        "Machete" => 0.25,
        "Dual Nikanas" => 1.0 / 6.0,
        _ => 0.0,
    }
}

/// The heavy attack of a melee weapon whose build does them: a copy of the
/// light attack with every damage type scaled to the export's heavy attack
/// damage (`melee.heavy_attack`), added to `weapon`'s attacks.
fn sim_heavy(
    weapon: &mut Weapon,
    attack: usize,
    mods: &[wf_engine::calc::ResolvedMod],
    at: u32,
    notes: &mut Vec<String>,
) -> Option<fight::SimHeavy> {
    let class = weapon.class.as_ref().map(|c| c.value.clone()).unwrap_or_default();
    if class == "Glaive" {
        notes.push(format!("{}: glaive heavy attacks (detonating a throw) are not modelled", weapon.name));
        return None;
    }
    let heavy = extra_num(weapon, &["export.heavyAttackDamage", "wiki.HeavyAttack"]).filter(|v| *v > 0.0);
    let light = weapon.attacks.get(attack)?;
    let total = wf_core::weapon::total_damage(&light.damage.value);
    let Some(heavy) = heavy.filter(|_| total > 0.0) else {
        notes.push(format!("{}: no heavy attack damage in the data; light attacks only", weapon.name));
        return None;
    };
    let mult = heavy / total;
    let mut h = light.clone();
    h.name = wf_engine::calc::HEAVY_ATTACK.into();
    h.index = weapon.attacks.len() as u32;
    h.parent = None;
    for v in h.damage.value.values_mut() {
        *v *= mult;
    }
    let slash_share = heavy_slash_share(&class);
    if slash_share > 0.0 && !h.forced_procs.iter().any(|f| f == "Slash") {
        h.forced_procs.push("Slash".into());
    }
    let index = weapon.attacks.len();
    weapon.attacks.push(h);
    let base_wind = extra_num(weapon, &["export.windUp", "wiki.WindUp"]).unwrap_or(0.5);
    let speed = melee_stat(mods, wf_core::Stat::HeavyAttackWindUp);
    let efficiency = melee_stat(mods, wf_core::Stat::HeavyAttackEfficiency).clamp(0.0, 0.9);
    // Crit chance marked "x2 for Heavy Attacks" and Riven crit count twice.
    let heavy_mods: Vec<wf_engine::calc::ResolvedMod> = mods
        .iter()
        .map(|m| {
            let mut m = m.clone();
            let riven = m.name.to_ascii_lowercase().contains("riven");
            let twice: Vec<_> = m
                .stats
                .iter()
                .filter(|st| {
                    st.stat == wf_core::Stat::CritChance
                        && (riven || st.raw.to_ascii_lowercase().contains("x2 for heavy attacks"))
                })
                .cloned()
                .collect();
            m.stats.extend(twice);
            m
        })
        .collect();
    notes.push(format!(
        "{}: heavy attack {heavy:.0} ({mult:.1}x light), wind-up {:.2} s, efficiency {:.0}%, heavy at combo {at}",
        weapon.name,
        base_wind / (1.0 + speed).max(0.01),
        efficiency * 100.0
    ));
    let crit_twice =
        heavy_mods.iter().map(|m| m.stats.len()).sum::<usize>() > mods.iter().map(|m| m.stats.len()).sum::<usize>();
    Some(fight::SimHeavy {
        attack: index,
        mods: heavy_mods,
        crit_twice,
        wind_up: base_wind / (1.0 + speed).max(0.01),
        efficiency,
        slash_share,
        at,
    })
}

/// The rotation, resolved to weapon indices; with one weapon held, none.
fn rotation(build: &Build, weapons: &[fight::SimWeapon], rules: &mut RulesUsed) -> Result<Vec<fight::Turn>, String> {
    let held: Vec<usize> = (0..weapons.len()).filter(|&i| !weapons[i].carried).collect();
    if held.len() < 2 {
        if build.rotation.is_some() {
            return Err("a rotation needs a loadout with another weapon to swap to".into());
        }
        return Ok(Vec::new());
    }
    let find = |name: &str| -> Result<usize, String> {
        let n = name.to_ascii_lowercase();
        held.iter().copied().find(|&i| weapons[i].role == n || (n != "main" && weapons[i].slot == n)).ok_or_else(|| {
            format!("rotation: no {name:?} weapon in the build or its loadout (main, primary, secondary, melee)")
        })
    };
    match &build.rotation {
        Some(steps) => steps
            .iter()
            .map(|s| Ok(fight::Turn { weapon: find(&s.weapon)?, within: s.within, loaded: s.loaded }))
            .collect(),
        None => {
            rules.add("switch.rotation");
            let mut turns = Vec::new();
            let melee = held.iter().copied().find(|&i| weapons[i].melee());
            if let Some(m) = melee {
                turns.push(fight::Turn { weapon: m, within: Some(fight::MELEE_WITHIN), loaded: false });
            }
            let gun = if weapons[0].melee() { held.iter().copied().find(|&i| !weapons[i].melee()) } else { Some(0) };
            turns.extend(gun.map(|g| fight::Turn { weapon: g, within: None, loaded: false }));
            Ok(turns)
        }
    }
}

/// Whether a weapon is the one an ability names ("Whipclaw" also covers
/// "Whipclaw Prime").
fn weapon_is_named(weapon: &str, named: &str) -> bool {
    let (w, n) = (named.to_ascii_lowercase(), weapon.to_ascii_lowercase());
    n == w || n.starts_with(&format!("{w} "))
}

/// The companion's side of a fight: its precepts (each modelled one, and
/// a note for the rest), its body, and whether and how far its weapon
/// attacks. Returns notes and rules for the report.
pub fn companion_setup(
    rc: &wf_engine::ResolvedCompanion,
    build: &Build,
    frame: Option<&wf_engine::ResolvedFrame>,
) -> (fight::SimCompanion, Vec<String>, Vec<&'static str>) {
    use wf_engine::precept::{self, PreceptEffect, Support};
    let mut notes = Vec::new();
    let mut rules = Vec::new();
    if rc.build.buffs.iter().any(|b| b.label == "Hunter Synergy") {
        rules.push("companion.hunter_synergy");
    }
    let mut precepts = Vec::new();
    let (mut none, mut not_yet, mut partly) = (Vec::new(), Vec::new(), Vec::new());
    for (name, lines) in &rc.precepts {
        if let Some(p) = precept::precept(name, lines) {
            if let Some(left) = p.partial {
                partly.push(format!("{name} (not: {left})"));
            }
            precepts.push(p);
            continue;
        }
        match precept::support(name, lines) {
            Support::Modelled => {}
            Support::NoCombatEffect => none.push(name.as_str()),
            Support::NotModelled(why) => not_yet.push(format!("{name} ({why})")),
        }
    }
    let who = &rc.companion.name;
    if !not_yet.is_empty() {
        notes.push(format!("{who}: not simulated: {}", not_yet.join(", ")));
    }
    if !partly.is_empty() {
        notes.push(format!("{who}: partly simulated: {}", partly.join(", ")));
    }
    if !none.is_empty() {
        notes.push(format!("{who}: no effect in a fight: {}", none.join(", ")));
    }
    let owner = frame.map_or_else(Default::default, |f| wf_engine::pet::Owner {
        health: f.stats.health,
        shield: f.stats.shield,
        armor: f.stats.armor,
    });
    let (core, bracket) = build.companion.as_ref().map_or((None, None), |c| (c.core.clone(), c.bracket.clone()));
    let body = wf_engine::pet::body(&rc.companion, &rc.precepts, owner, core.as_deref(), bracket.as_deref());
    notes.extend(body.notes.iter().cloned());
    rules.push("companion.body");
    if rc.companion.kind == wf_core::CompanionKind::Moa && rc.companion.health.is_none() {
        rules.push("companion.moa_body");
    }
    let has = |names: &[&str]| rc.precepts.iter().any(|(n, _)| names.contains(&n.to_ascii_lowercase().as_str()));
    if has(&[
        "link vitality",
        "link redirection",
        "link fiber",
        "enhanced vitality",
        "calculated redirection",
        "metal fiber",
    ]) {
        rules.push("companion.link_mods");
    }
    if has(&["regen", "primed regen", "medi-pet kit", "repair kit"]) {
        rules.push("companion.recovery_mods");
    }
    let range = precepts.iter().find_map(|p| match p.effect {
        PreceptEffect::WeaponAttack { range } => Some(range),
        _ => None,
    });
    let sentinel = rc.companion.kind == wf_core::CompanionKind::Sentinel;
    if sentinel {
        rules.push("companion.weapon_precept");
        if range.is_none() {
            notes.push(format!(
                "{who}: no Assault Mode (or its own attack precept): its weapon {} does not attack",
                rc.weapon.name
            ));
        }
    }
    let sim = fight::SimCompanion {
        name: who.clone(),
        weapon: rc.weapon.clone(),
        attack: rc.attack_index,
        mods: rc.mods.clone(),
        build: rc.build.clone(),
        precepts,
        body,
        melee: rc.weapon.magazine.is_none() && !sentinel,
        attacks: !sentinel || range.is_some(),
        range: if sentinel { range } else { None },
    };
    (sim, notes, rules)
}
