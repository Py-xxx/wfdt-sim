//! Ability scripts. Each ability is a short Rhai script with an `on_cast`
//! function that reads the ability's imported numbers (already scaled by
//! the frame's stats) and says what the cast does: weapon buffs, a channel,
//! cast time. The engine and simulator apply the result; scripts cannot
//! touch files, the network or the fight directly.
//!
//! Built-in scripts live in `scripts/`; scripts written through the MCP
//! server (`draft_script` → `validate_script` → `promote_script`) are
//! stored in the database and take precedence once promoted.

use rhai::{Dynamic, Engine, EvalAltResult, Scope, AST};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use wf_core::{Ability, DamageType, Scaling};
use wf_engine::frame::{
    CastOutcome, Casting, Defense, EnemyEffect, FrameStats, Grow, HeatChange, PerTarget, Sacrifice, SlotAbility,
    TimedBuff, Wall,
};
use wf_engine::{rules, Buff};

/// The script API, as given to script authors (and Claude).
pub const API: &str = r#"An ability script defines `fn on_cast(a)`. `a` reads the ability and records what the cast does.

Reading numbers (max rank; percentages come back as fractions, 50% -> 0.5):
  a.value(label)  value whose label contains `label` (case-insensitive), scaled by the
                  stat that scales it (strength, duration, range); "strength", "duration"
                  and "range" also name a field's only value. Helminth values are used when
                  the ability is subsumed and its article states them.
  a.raw(label)    the same value, unscaled
  a.has(label)    whether such a value exists
  a.upper(label), a.raw_upper(label)   the top of a range ("10-50 / ... / 40-85 %": 0.85),
                  scaled or not; the value itself when it is not a range
  a.count(label)  the count after a value ("20%×4": 4); 1 when none is written
  a.strength, a.duration, a.range, a.efficiency   the frame's stats (1.0 = 100%)
  a.battery       Gauss's battery level, 0 to 1 (the build's `battery`, else 0.75)
  a.health, a.shield, a.armor                      the frame's modded health, shields, armor
  a.base_health, a.base_shield, a.base_armor       the same before mods (rank 30)
  a.helminth      true when cast through the Helminth

Saying what the cast does:
  a.buff(kind, value, seconds)   a weapon buff; seconds <= 0 lasts while a channel is on
       kind: base_damage | faction | multiplier | multishot | fire_rate | reload_speed |
             crit_chance | crit_chance_flat | crit_damage | crit_damage_multiplier |
             attack_speed (melee only) | gun_fire_rate (guns only) |
             melee_crit_chance_flat (final crit chance, melee only) |
             status_chance | status_damage | status_duration |
             element:<Type> | extra_hit:<Type> | vulnerability | vulnerability:<Type>
  a.channel(weapon)              channelled: drains energy while on; weapon = the Exalted
                                 weapon it gives, or "" for none
  a.channel_drain(x)             the channel's base drain per second in place of the article's
                                 (Gloom 0: it drains per enemy instead, see mark aura)
  a.cast_time(seconds)           cast animation before Casting Speed (default 1 s)
  a.energy_cost(x)               base energy cost, where the article gives none or 0
                                 (Efficiency still applies)
  a.cost_per_target              the article's energy per enemy affected (0 if none)
  a.refreshable()                recasting while active refreshes it (default: no recast
                                 until it ends)
  a.energy_multiplier(x, seconds) energy from every source × x while active
  a.placed()                     an object that stays all fight (a Reservoir): no recast, no drain
  a.variant                      the form the build asked for (cast plan "variant"), or ""

What the cast does to enemies (maps; distances in metres from the player; types like "Heat"):
  a.mark(#{seconds, radius, wave_start, wave_speed, vulnerability, immobilize, disarm, slow, growth,
           explosion: #{type, damage, radius, falloff, status_chance},
           sparks: #{chance, multiplier, type, crit_multiplier, cap, radius, status_chance}})
                                 marks enemies in range (a wave: reached at
                                 (distance - wave_start) / wave_speed s); vulnerability 1.0 = x2 damage;
                                 explosion when a marked enemy dies; sparks when it is damaged;
                                 growth: hits on it crit at 300% (Crystallize);
                                 disarm: it cannot attack the player while marked (blind, held);
                                 slow 0.5: it attacks (and moves) half as often while marked;
                                 pull: #{to, speed, reach, on_player}: marked enemies (and any within
                                 reach of the anchor) move at speed m/s to within `to` m of the marked
                                 enemy nearest the player, or of the player with on_player
  a.strike(#{hits: [#{type, damage}], radius, procs})          damage once to enemies in range
  a.pulse(#{hit: #{type, damage}, every, targets, radius, seconds, count, status_chance})
                                 damage every `every` s to the nearest `targets` enemies in range
  a.beam(#{hits: [#{type, damage}], every, seconds, procs})    while on, each weapon hit sends
                                 these hits at the enemy hit (at most once per `every` s)
  a.pulse(#{..., infected_multiplier, ramp})  infected_multiplier: damage times this on infected
                                 enemies (Miasma x4); ramp: each hit adds this to the damage of
                                 every later hit, itself included (Prism +0.25)
  a.mark(#{..., spread_on_death, armor_strip})  spread_on_death: a marked infected enemy spreads
                                 its infection however it dies; armor_strip 0.5: half its armor
                                 gone for good (Fire Blast)
  a.mark(#{..., line_width, recast_unaffected, recast_wave, aura, drain_per_enemy, drain_cap, pillage})
                                 line_width 2.5: only enemies in a strip that wide toward the
                                 nearest enemy, twice as wide at full radius (Condemn);
                                 recast_unaffected: kept up by casting again on enemies it doesn't
                                 hold (Ensnare); recast_wave: cast again when at least half the
                                 enemies in reach are without it, a new wave (Molecular Prime); aura: not put on enemies, it holds those inside its
                                 radius while on, growing from wave_start at wave_speed (Gloom);
                                 drain_per_enemy, drain_cap: energy per s per enemy in the aura
                                 (after Efficiency and Duration), at most drain_cap enemies;
                                 pillage 0.25: takes 25% of current shields, else of armor, and gives
                                 the player the total as shields and overshields after the cast
  a.mark(#{..., targets, cone, armor_reduction, curse, field})
                                 targets: at most this many, nearest first (Terrify 20; 1 = the
                                 player's target); cone: only within this many degrees around the
                                 nearest enemy (Collective Curse 65); armor_reduction 0.6: armor
                                 down 60% while marked (Terrify); curse 0.5: the player's weapon
                                 and ability damage to one marked enemy reaches each other one of
                                 the cast at 50% (cap it at 1.0 yourself);
                                 field: #{radius, absorb, type, edge, explosion} stores `absorb` of
                                 the player's bullet damage on enemies within radius of the marked
                                 one and deals the stored total per second to them (Magnetize);
                                 explosion when the marked enemy dies, at the field's end
  a.infect(#{type, dps, growth, growth_cap, status_chance, spores, range, spread_radius,
             spread_max, reset_decay, decay, decay_every})
                                 Spores: `spores` on the nearest enemy within range; each deals
                                 the current dps (+ a proc chance) per second; dps grows by growth
                                 per infected enemy (up to growth_cap) each second; a host killed
                                 by the player's weapon or abilities (or the first host, however)
                                 gives one spore to every enemy within spread_radius (at most
                                 spread_max each); with none infected, dps loses reset_decay, then
                                 decay every decay_every s, down to dps; recast when none is left
  a.burst(#{seconds})            while on, weapon hits on an infected enemy spread it (Toxic Lash)
  a.clones(#{count, share, melee_count, melee_share, seconds, keep_chances, summon})
                                 holograms: each copies the player's weapon hits at `share` of the
                                 damage (melee weapons: melee_count, melee_share); crit and status
                                 chance x share while share < 1 unless keep_chances; summon: an AI
                                 ally that repeats only the share of hits a summon spends attacking
  a.weapon_cast(weapon, radius)  each attack of this Exalted weapon is one cast: it costs the
                                 ability's energy and takes its cast time, and hits every enemy
                                 within radius of its target (Whipclaw); the build's "weapon" must
                                 be it
What grows with the fight:
  a.grow(#{buff, base, per_health_lost, per_shield_lost, per_kill, kills, per_absorbed, cap,
           weak_point_multiplier, weak_point_cap, collect, seconds})
                                 buff: a buff kind (as in a.buff), "armor" (a share of base
                                 armor) or "armor_points" (flat armor, Defy); value = base + per point of health / shields lost + per
                                 kill (kills: ranged | melee | any player weapon kill) + per point
                                 of damage the cast's invulnerability stopped, at most cap; it
                                 gathers for `collect` s, then acts for `seconds` (Covenant), or
                                 acts at once while gathering (collect 0: Vex Armor); head hits
                                 get value x weak_point_multiplier, at most weak_point_cap
What the cast does for the player (fractions: 0.8 = 80% less damage):
  a.defense(#{seconds, damage_reduction, cap, charges, per_charge, charge_every, radius,
              per_kill, decay, floor, ranged_only, overguard, overshield, invulnerable,
              heal_per_s, health_bonus, armor_bonus, evasion, lifesteal})
                                 on from the cast for `seconds` (default: as long as the cast's
                                 other effects); reduction = damage_reduction + per_charge x
                                 charges left, at most cap; one charge leaves every charge_every s
                                 while an enemy is within radius (Null Star); per_kill adds and
                                 decay (per s) removes reduction down to floor (Preserving Shell);
                                 ranged_only: not against melee (Shatter Shield); overguard,
                                 overshield, invulnerable (s) come once at the cast;
                                 evasion 0.5: half of enemy shots miss while on (Razorwing);
                                 lifesteal 0.05: heals 5% of weapon and ability damage dealt (Gloom);
                                 blocks: enemy hits stopped outright, one charge each, each
                                 giving block_invulnerable s of invulnerability (Mesmer Skin)
How the cast plays out (ability realism):
  a.one_handed()                 a one-handed action: the player keeps firing while casting
  a.holster()                    while on, the player cannot fire guns (Spectral Scream)
  a.drain(x)                     x energy per second after Efficiency and Duration, as a channel's drain
  a.energy_per_target(cap)       costs the article's energy per enemy (after Efficiency) for each enemy
                                 its strike or mark reaches, at most cap of them (Inferno)
  a.heat(#{rate, take})          adds rate to the heat rate of a heat-building defense and removes
                                 `take` of its heat (Inferno +0.03, Fire Blast -0.02 and 0.5)
  a.sacrifice(#{base, per_shield, max})  lasts base + per_shield x the shields sacrificed at the cast,
                                 at most max s; shields drop to 0 (Penance)
  a.wall(#{width, distance})     a wall placed in front of the player: the cast's weapon buffs apply only
                                 to gun hits on enemies seen through it (Electric Shield)
  a.extra_hit(#{type, gun, melee, seconds, forced_proc, infected_twice})
                                 an Extra Hit of `type`: `gun` share for guns, `melee` for melee weapons;
                                 forced_proc: each hit forces a proc ticking on the extra hit; infected_twice:
                                 it lands twice on infected enemies (Toxic Lash)
  a.defense(#{..., heat_reduction, heat_rate, heat_drain})  heat-building reduction (Immolation): heat
                                 rises from 0 at heat_rate per s; the reduction goes from damage_reduction
                                 to heat_reduction at full heat, where energy drain grows by heat_drain per s
  a.pulse(#{..., cone, heat_bonus, chain, around_marked})  cone: only within this many degrees around the
                                 nearest enemy; heat_bonus: x(1 + this x heat at the cast); chain: each hit
                                 enemy passes the hit to one more within this radius; around_marked: every
                                 enemy carrying the cast's mark hits everyone within this radius of it
  a.strike(#{..., cone})         only within this many degrees around the nearest enemy
  a.mark(#{..., spread, weapon_cast_multiplier, weapon_cast_share, weapon_cast_immune})
                                 spread: the mark passes to unmarked enemies within this radius each second;
                                 weapon-cast (Whipclaw) hits on it x multiplier; share: such a hit reaches
                                 the cast's other marked enemies at this share; immune: no vulnerability for them
  a.rule(id)                     the mechanics rule this behaviour rests on (see list_mechanics)
  a.note(text)                   something the script leaves out

Example (Roar):
  fn on_cast(a) {
      a.rule("ability.roar");
      a.buff("faction", a.value("strength"), a.value("duration"));
  }
"#;

const BUILTIN: [(&str, &str); 56] = [
    ("rhino_stomp", include_str!("../scripts/rhino_stomp.rhai")),
    ("terrify", include_str!("../scripts/terrify.rhai")),
    ("soul_punch", include_str!("../scripts/soul_punch.rhai")),
    ("magnetize", include_str!("../scripts/magnetize.rhai")),
    ("polarize", include_str!("../scripts/polarize.rhai")),
    ("redline", include_str!("../scripts/redline.rhai")),
    ("thermal_sunder", include_str!("../scripts/thermal_sunder.rhai")),
    ("kinetic_plating", include_str!("../scripts/kinetic_plating.rhai")),
    ("celestial_twin", include_str!("../scripts/celestial_twin.rhai")),
    ("defy", include_str!("../scripts/defy.rhai")),
    ("primal_fury", include_str!("../scripts/primal_fury.rhai")),
    ("wrathful_advance", include_str!("../scripts/wrathful_advance.rhai")),
    ("collective_curse", include_str!("../scripts/collective_curse.rhai")),
    ("preserving_shell", include_str!("../scripts/preserving_shell.rhai")),
    ("shatter_shield", include_str!("../scripts/shatter_shield.rhai")),
    ("gloom", include_str!("../scripts/gloom.rhai")),
    ("pillage", include_str!("../scripts/pillage.rhai")),
    ("iron_skin", include_str!("../scripts/iron_skin.rhai")),
    ("molecular_prime", include_str!("../scripts/molecular_prime.rhai")),
    ("null_star", include_str!("../scripts/null_star.rhai")),
    ("breach_surge", include_str!("../scripts/breach_surge.rhai")),
    ("reservoirs", include_str!("../scripts/reservoirs.rhai")),
    ("prismatic_gem", include_str!("../scripts/prismatic_gem.rhai")),
    ("crystallize", include_str!("../scripts/crystallize.rhai")),
    ("fractured_blast", include_str!("../scripts/fractured_blast.rhai")),
    ("roar", include_str!("../scripts/roar.rhai")),
    ("shooting_gallery", include_str!("../scripts/shooting_gallery.rhai")),
    ("xatas_whisper", include_str!("../scripts/xatas_whisper.rhai")),
    ("nourish", include_str!("../scripts/nourish.rhai")),
    ("peacemaker", include_str!("../scripts/peacemaker.rhai")),
    ("razorwing", include_str!("../scripts/razorwing.rhai")),
    ("tribute", include_str!("../scripts/tribute.rhai")),
    ("spores", include_str!("../scripts/spores.rhai")),
    ("toxic_lash", include_str!("../scripts/toxic_lash.rhai")),
    ("miasma", include_str!("../scripts/miasma.rhai")),
    ("vex_armor", include_str!("../scripts/vex_armor.rhai")),
    ("elemental_ward", include_str!("../scripts/elemental_ward.rhai")),
    ("effigy", include_str!("../scripts/effigy.rhai")),
    ("spectral_scream", include_str!("../scripts/spectral_scream.rhai")),
    ("eclipse", include_str!("../scripts/eclipse.rhai")),
    ("hall_of_mirrors", include_str!("../scripts/hall_of_mirrors.rhai")),
    ("prism", include_str!("../scripts/prism.rhai")),
    ("whipclaw", include_str!("../scripts/whipclaw.rhai")),
    ("ensnare", include_str!("../scripts/ensnare.rhai")),
    ("strangledome", include_str!("../scripts/strangledome.rhai")),
    ("fire_blast", include_str!("../scripts/fire_blast.rhai")),
    ("immolation", include_str!("../scripts/immolation.rhai")),
    ("inferno", include_str!("../scripts/inferno.rhai")),
    ("electric_shield", include_str!("../scripts/electric_shield.rhai")),
    ("shock", include_str!("../scripts/shock.rhai")),
    ("discharge", include_str!("../scripts/discharge.rhai")),
    ("speed", include_str!("../scripts/speed.rhai")),
    ("covenant", include_str!("../scripts/covenant.rhai")),
    ("penance", include_str!("../scripts/penance.rhai")),
    ("condemn", include_str!("../scripts/condemn.rhai")),
    ("mesmer_skin", include_str!("../scripts/mesmer_skin.rhai")),
];

/// The built-in scripts: (key, source).
pub fn builtins() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUILTIN.iter().copied()
}

/// Script key for an ability name: "Xata's Whisper" -> "xatas_whisper".
pub fn key(name: &str) -> String {
    let mut k = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            k.push(c.to_ascii_lowercase());
        } else if (c.is_whitespace() || c == '-') && !k.ends_with('_') {
            k.push('_');
        }
    }
    k.trim_matches('_').to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Builtin,
    Promoted,
}

/// What a cast recorded, before it becomes a `CastOutcome`.
#[derive(Debug, Default)]
struct Out {
    effects: Vec<(Buff, f64)>,
    channel: Option<String>,
    drain_base: Option<f64>,
    cast_time: Option<f64>,
    refreshable: bool,
    energy_multiplier: Option<(f64, f64)>,
    placed: bool,
    enemy: Vec<EnemyEffect>,
    defense: Vec<Defense>,
    grows: Vec<Grow>,
    weapon_attack: Option<f64>,
    casting: Casting,
    /// Base energy cost the script sets where the article's is missing or 0.
    cost: Option<f64>,
    rules: Vec<&'static str>,
    notes: Vec<String>,
}

struct State {
    ability: Ability,
    helminth: bool,
    variant: Option<String>,
    stats: FrameStats,
    out: Out,
}

#[derive(Clone)]
struct Cast(Rc<RefCell<State>>);

type R<T> = Result<T, Box<EvalAltResult>>;

fn err<T>(msg: String) -> R<T> {
    Err(msg.into())
}

fn num(d: &Dynamic, what: &str) -> R<f64> {
    if let Ok(f) = d.as_float() {
        return Ok(f);
    }
    if let Ok(i) = d.as_int() {
        return Ok(i as f64);
    }
    err(format!("{what} must be a number, got {}", d.type_name()))
}

/// Which number of a value a lookup reads.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Value,
    Upper,
    Count,
}

impl Cast {
    fn lookup(&self, label: &str, scaled: bool) -> R<f64> {
        self.lookup_part(label, scaled, Part::Value)
    }

    fn lookup_part(&self, label: &str, scaled: bool, part: Part) -> R<f64> {
        let st = self.0.borrow();
        let Some(v) = st.ability.value(label) else {
            let labels: Vec<String> = st
                .ability
                .values
                .iter()
                .map(|v| if v.label.is_empty() { format!("({:?})", v.scaling).to_lowercase() } else { v.label.clone() })
                .collect();
            return err(format!("{} has no value {label:?}; it has: {}", st.ability.name, labels.join(", ")));
        };
        let ranks = match (part, &v.helminth, st.helminth) {
            (Part::Upper, _, _) => v.upper.as_ref().unwrap_or(&v.ranks),
            (Part::Count, _, _) => match &v.counts {
                Some(c) => return Ok(c.last().copied().unwrap_or(1.0)),
                None => return Ok(1.0),
            },
            (_, Some(h), true) => h,
            _ => &v.ranks,
        };
        let mut x = ranks.last().copied().unwrap_or(0.0);
        if v.unit == "%" {
            x /= 100.0;
        }
        if scaled {
            x *= match v.scaling {
                Scaling::Strength => st.stats.strength,
                Scaling::Duration => st.stats.duration,
                Scaling::Range => st.stats.range,
                Scaling::Efficiency => st.stats.efficiency,
                Scaling::None => 1.0,
            };
        }
        Ok(x)
    }

    fn buff(&mut self, kind: &str, value: f64, seconds: f64) -> R<()> {
        let (name, dt) = match kind.split_once(':') {
            Some((k, t)) => (k.trim(), Some(DamageType::parse_name(t))),
            None => (kind.trim(), None),
        };
        if let Some(DamageType::Other(t)) = &dt {
            return err(format!("unknown damage type {t:?}"));
        }
        let mut j = serde_json::json!({"label": self.0.borrow().ability.name, "kind": name, "value": value});
        if let Some(dt) = &dt {
            j["damage_type"] = serde_json::Value::String(dt.as_str().to_string());
        }
        let buff: Buff = serde_json::from_value(j).map_err(|e| format!("buff kind {kind:?}: {e}"))?;
        self.0.borrow_mut().out.effects.push((buff, seconds));
        Ok(())
    }
}

/// A script value as JSON; `type` fields become canonical damage type names.
fn to_json(d: &Dynamic, key: &str) -> R<serde_json::Value> {
    use serde_json::Value;
    if let Ok(b) = d.as_bool() {
        return Ok(Value::Bool(b));
    }
    if d.is_int() || d.is_float() {
        let x = num(d, key)?;
        if !x.is_finite() {
            return err(format!("{key} is not a finite number"));
        }
        if x.fract() == 0.0 && x.abs() < 1e15 {
            return Ok(serde_json::json!(x as i64));
        }
        return Ok(serde_json::json!(x));
    }
    if d.is_string() {
        let s = d.clone().into_string().unwrap_or_default();
        if key == "type" {
            return match DamageType::parse_name(&s) {
                DamageType::Other(t) => err(format!("unknown damage type {t:?}")),
                dt => Ok(Value::String(dt.as_str().to_string())),
            };
        }
        return Ok(Value::String(s));
    }
    if d.is_array() {
        let a = d.clone().into_array().unwrap_or_default();
        return a.iter().map(|x| to_json(x, key)).collect::<R<Vec<_>>>().map(Value::Array);
    }
    if let Some(m) = d.clone().try_cast::<rhai::Map>() {
        let mut o = serde_json::Map::new();
        for (k, v) in m {
            o.insert(k.to_string(), to_json(&v, k.as_str())?);
        }
        return Ok(Value::Object(o));
    }
    if d.is_unit() {
        return Ok(Value::Null);
    }
    err(format!("{key}: cannot use a {}", d.type_name()))
}

impl Cast {
    fn enemy(&mut self, kind: &str, m: rhai::Map) -> R<()> {
        let mut j = to_json(&Dynamic::from_map(m), kind)?;
        j["kind"] = serde_json::Value::String(kind.to_string());
        let e: EnemyEffect = serde_json::from_value(j).map_err(|x| format!("{kind}: {x}"))?;
        let bad = |what: &str, x: f64| -> R<()> {
            if x.is_finite() && x > 0.0 {
                Ok(())
            } else {
                err(format!("{kind}: {what} must be above 0, got {x}"))
            }
        };
        match &e {
            EnemyEffect::Mark(mk) => {
                bad("seconds", mk.seconds)?;
                bad("radius", mk.radius)?;
                if let Some(sp) = &mk.sparks {
                    bad("sparks.radius", sp.radius)?;
                }
                if let Some(x) = &mk.explosion {
                    bad("explosion.radius", x.radius)?;
                }
                if !(0.0..=360.0).contains(&mk.cone) {
                    return err(format!("{kind}: cone is 0 to 360 degrees, got {}", mk.cone));
                }
                for (what, v) in [
                    ("armor_reduction", mk.armor_reduction),
                    ("curse", mk.curse),
                    ("line_width", mk.line_width),
                    ("drain_per_enemy", mk.drain_per_enemy),
                    ("pillage", mk.pillage),
                ] {
                    if !(v.is_finite() && v >= 0.0) {
                        return err(format!("{kind}: {what} must be 0 or more, got {v}"));
                    }
                }
                if let Some(f) = &mk.field {
                    bad("field.radius", f.radius)?;
                    if !(0.0..=1.0).contains(&f.absorb) || !(0.0..=1.0).contains(&f.edge) {
                        return err(format!("{kind}: field absorb and edge are fractions from 0 to 1"));
                    }
                    if let Some(x) = &f.explosion {
                        bad("field.explosion.radius", x.radius)?;
                    }
                }
            }
            EnemyEffect::Strike { radius, .. } => bad("radius", *radius)?,
            EnemyEffect::Pulse { every, radius, seconds, .. } => {
                bad("radius", *radius)?;
                bad("seconds", *seconds)?;
                if *every < 0.1 {
                    return err(format!("{kind}: every must be at least 0.1 s"));
                }
            }
            EnemyEffect::Beam { every, seconds, .. } => {
                bad("seconds", *seconds)?;
                if *every < 0.05 {
                    return err(format!("{kind}: every must be at least 0.05 s"));
                }
            }
            EnemyEffect::Infect(x) => {
                bad("dps", x.dps)?;
                bad("range", x.range)?;
                bad("spread_radius", x.spread_radius)?;
                bad("decay_every", x.decay_every)?;
                if x.spores == 0 {
                    return err(format!("{kind}: spores must be at least 1"));
                }
                for (what, v) in [("reset_decay", x.reset_decay), ("decay", x.decay)] {
                    if !(0.0..1.0).contains(&v) {
                        return err(format!("{kind}: {what} is a fraction below 1, got {v}"));
                    }
                }
            }
            EnemyEffect::Burst { seconds } => bad("seconds", *seconds)?,
            EnemyEffect::Clones { count, share, melee_count, melee_share, seconds, .. } => {
                bad("seconds", *seconds)?;
                bad("share", *share)?;
                bad("melee_share", melee_share.unwrap_or(*share))?;
                for c in [*count, melee_count.unwrap_or(*count)] {
                    if c == 0 || c > 16 {
                        return err(format!("{kind}: counts must be 1 to 16, got {c}"));
                    }
                }
            }
        }
        self.0.borrow_mut().out.enemy.push(e);
        Ok(())
    }

    /// An Extra Hit with its gun and melee shares (Toxic Lash).
    fn extra_hit(&mut self, m: rhai::Map) -> R<()> {
        let get = |k: &str| m.get(k).cloned();
        let ty = get("type").and_then(|d| d.into_string().ok()).ok_or("extra_hit: give type")?;
        let dt = match DamageType::parse_name(&ty) {
            DamageType::Other(t) => return err(format!("unknown damage type {t:?}")),
            dt => dt,
        };
        let seconds = num(&get("seconds").ok_or("extra_hit: give seconds")?, "seconds")?;
        let flag = |k: &str| get(k).and_then(|d| d.as_bool().ok()).unwrap_or(false);
        let (forced_proc, infected_twice) = (flag("forced_proc"), flag("infected_twice"));
        for k in m.keys() {
            if !["type", "gun", "melee", "seconds", "forced_proc", "infected_twice"].contains(&k.as_str()) {
                return err(format!("extra_hit: unknown field {k:?}"));
            }
        }
        let label = self.0.borrow().ability.name.clone();
        for (only, key) in [("gun", "gun"), ("melee", "melee")] {
            let Some(v) = get(key) else { continue };
            let value = num(&v, key)?;
            let buff = Buff {
                label: label.clone(),
                kind: wf_engine::BuffKind::ExtraHit {
                    damage_type: dt.clone(),
                    only: Some(only.to_string()),
                    forced_proc,
                    infected_twice,
                },
                value,
            };
            self.0.borrow_mut().out.effects.push((buff, seconds));
        }
        Ok(())
    }

    fn grow(&mut self, m: rhai::Map) -> R<()> {
        let mut j = to_json(&Dynamic::from_map(m), "grow")?;
        // "buff": a buff kind as in a.buff; "armor" grows the Warframe's armor.
        let kind = j.get("buff").and_then(|b| b.as_str()).map(str::to_string);
        match kind.as_deref() {
            Some(k @ ("armor" | "armor_points")) => {
                j[k] = serde_json::Value::Bool(true);
                j.as_object_mut().map(|o| o.remove("buff"));
            }
            Some(k) => {
                let before = self.0.borrow().out.effects.len();
                self.buff(k, 0.0, 1.0)?;
                let (b, _) = self.0.borrow_mut().out.effects.remove(before);
                j["buff"] = serde_json::to_value(b).map_err(|e| e.to_string())?;
            }
            None => return err("grow: give buff (a buff kind, or \"armor\")".into()),
        }
        let g: Grow = serde_json::from_value(j).map_err(|x| format!("grow: {x}"))?;
        if let Some(k) = &g.kills {
            if !matches!(k.as_str(), "ranged" | "melee" | "any") {
                return err(format!("grow: kills is ranged, melee or any, got {k:?}"));
            }
        }
        for (what, x) in [("cap", g.cap), ("seconds", g.seconds)] {
            if !(x.is_finite() && x > 0.0) {
                return err(format!("grow: {what} must be above 0, got {x}"));
            }
        }
        for (what, x) in [
            ("base", g.base),
            ("per_health_lost", g.per_health_lost),
            ("per_shield_lost", g.per_shield_lost),
            ("per_kill", g.per_kill),
            ("per_absorbed", g.per_absorbed),
            ("collect", g.collect),
            ("weak_point_multiplier", g.weak_point_multiplier),
            ("weak_point_cap", g.weak_point_cap),
        ] {
            if !(x.is_finite() && x >= 0.0) {
                return err(format!("grow: {what} must be 0 or more, got {x}"));
            }
        }
        self.0.borrow_mut().out.grows.push(g);
        Ok(())
    }

    fn defense(&mut self, m: rhai::Map) -> R<()> {
        let j = to_json(&Dynamic::from_map(m), "defense")?;
        let d: Defense = serde_json::from_value(j).map_err(|x| format!("defense: {x}"))?;
        let fraction = |what: &str, x: f64| -> R<()> {
            if (0.0..=1.0).contains(&x) {
                Ok(())
            } else {
                err(format!("defense: {what} is a fraction between 0 and 1 (0.5 = 50%), got {x}"))
            }
        };
        // Strength can take a reduction past 100%; `cap` (at most 1) stops it.
        fraction("floor", d.floor)?;
        fraction("evasion", d.evasion)?;
        fraction("lifesteal", d.lifesteal)?;
        if let Some(c) = d.cap {
            fraction("cap", c)?;
        }
        for (what, x) in [
            ("damage_reduction", d.damage_reduction),
            ("per_charge", d.per_charge),
            ("per_kill", d.per_kill),
            ("decay", d.decay),
            ("charge_every", d.charge_every),
            ("radius", d.radius),
            ("overguard", d.overguard),
            ("overshield", d.overshield),
            ("invulnerable", d.invulnerable),
            ("heal_per_s", d.heal_per_s),
            ("health_bonus", d.health_bonus),
            ("armor_bonus", d.armor_bonus),
            ("block_invulnerable", d.block_invulnerable),
        ] {
            if !(x.is_finite() && x >= 0.0) {
                return err(format!("defense: {what} must be 0 or more, got {x}"));
            }
        }
        if let Some(sec) = d.seconds {
            if !(sec.is_finite() && sec > 0.0) {
                return err(format!("defense: seconds must be above 0, got {sec}"));
            }
        }
        if d.charge_every > 0.0 && d.radius <= 0.0 {
            return err("defense: charge_every needs the radius enemies must be within".into());
        }
        self.0.borrow_mut().out.defense.push(d);
        Ok(())
    }
}

fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(200_000);
    e.set_max_call_levels(32);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(10_000);
    e.set_max_array_size(1_000);
    e.set_max_map_size(1_000);
    e.set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
    e.disable_symbol("eval");
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});

    e.register_type_with_name::<Cast>("Cast");
    e.register_fn("value", |a: &mut Cast, label: &str| a.lookup(label, true));
    e.register_fn("raw", |a: &mut Cast, label: &str| a.lookup(label, false));
    e.register_fn("upper", |a: &mut Cast, label: &str| a.lookup_part(label, true, Part::Upper));
    e.register_fn("raw_upper", |a: &mut Cast, label: &str| a.lookup_part(label, false, Part::Upper));
    e.register_fn("count", |a: &mut Cast, label: &str| a.lookup_part(label, false, Part::Count));
    e.register_fn("has", |a: &mut Cast, label: &str| a.0.borrow().ability.value(label).is_some());
    e.register_get("strength", |a: &mut Cast| a.0.borrow().stats.strength);
    e.register_get("battery", |a: &mut Cast| a.0.borrow().stats.battery);
    e.register_get("duration", |a: &mut Cast| a.0.borrow().stats.duration);
    e.register_get("range", |a: &mut Cast| a.0.borrow().stats.range);
    e.register_get("efficiency", |a: &mut Cast| a.0.borrow().stats.efficiency);
    e.register_get("helminth", |a: &mut Cast| a.0.borrow().helminth);
    e.register_get("armor", |a: &mut Cast| a.0.borrow().stats.armor);
    e.register_get("health", |a: &mut Cast| a.0.borrow().stats.health);
    e.register_get("shield", |a: &mut Cast| a.0.borrow().stats.shield);
    e.register_get("base_health", |a: &mut Cast| a.0.borrow().stats.base_health);
    e.register_get("base_shield", |a: &mut Cast| a.0.borrow().stats.base_shield);
    e.register_get("base_armor", |a: &mut Cast| a.0.borrow().stats.base_armor);
    e.register_get("cost_per_target", |a: &mut Cast| a.0.borrow().ability.cost_per_target.unwrap_or(0.0));
    e.register_fn("energy_cost", |a: &mut Cast, x: Dynamic| -> R<()> {
        let x = num(&x, "energy cost")?;
        if !(0.0..=1000.0).contains(&x) {
            return err(format!("energy cost {x} is out of range"));
        }
        a.0.borrow_mut().out.cost = Some(x);
        Ok(())
    });
    e.register_fn("defense", |a: &mut Cast, m: rhai::Map| a.defense(m));
    e.register_get("variant", |a: &mut Cast| a.0.borrow().variant.clone().unwrap_or_default());
    e.register_fn("placed", |a: &mut Cast| {
        a.0.borrow_mut().out.placed = true;
    });
    e.register_fn("grow", |a: &mut Cast, m: rhai::Map| a.grow(m));
    e.register_fn("weapon_cast", |a: &mut Cast, weapon: &str, radius: Dynamic| -> R<()> {
        let radius = num(&radius, "weapon_cast radius")?;
        if weapon.is_empty() || !(radius.is_finite() && radius >= 0.0) {
            return err("weapon_cast: name the Exalted weapon and a radius of 0 or more".into());
        }
        let mut st = a.0.borrow_mut();
        st.out.channel = Some(weapon.to_string());
        st.out.weapon_attack = Some(radius);
        Ok(())
    });
    for kind in ["mark", "strike", "pulse", "beam", "infect", "burst", "clones"] {
        e.register_fn(kind, move |a: &mut Cast, m: rhai::Map| a.enemy(kind, m));
    }
    e.register_fn("buff", |a: &mut Cast, kind: &str, v: Dynamic, s: Dynamic| -> R<()> {
        let (v, s) = (num(&v, "buff value")?, num(&s, "buff seconds")?);
        a.buff(kind, v, s)
    });
    e.register_fn("channel", |a: &mut Cast, weapon: &str| {
        a.0.borrow_mut().out.channel = Some(weapon.to_string());
    });
    e.register_fn("channel_drain", |a: &mut Cast, x: Dynamic| -> R<()> {
        let x = num(&x, "channel drain")?;
        if !(x.is_finite() && x >= 0.0) {
            return err(format!("channel_drain: energy per second is 0 or more, got {x}"));
        }
        a.0.borrow_mut().out.drain_base = Some(x);
        Ok(())
    });
    e.register_fn("cast_time", |a: &mut Cast, s: Dynamic| -> R<()> {
        let s = num(&s, "cast time")?;
        if !(0.0..=10.0).contains(&s) {
            return err(format!("cast time {s} s is out of range"));
        }
        a.0.borrow_mut().out.cast_time = Some(s);
        Ok(())
    });
    e.register_fn("refreshable", |a: &mut Cast| {
        a.0.borrow_mut().out.refreshable = true;
    });
    e.register_fn("energy_multiplier", |a: &mut Cast, x: Dynamic, s: Dynamic| -> R<()> {
        let (x, s) = (num(&x, "energy multiplier")?, num(&s, "seconds")?);
        a.0.borrow_mut().out.energy_multiplier = Some((x, s));
        Ok(())
    });
    e.register_fn("one_handed", |a: &mut Cast| {
        a.0.borrow_mut().out.casting.one_handed = true;
    });
    e.register_fn("holster", |a: &mut Cast| {
        a.0.borrow_mut().out.casting.holsters = true;
    });
    e.register_fn("drain", |a: &mut Cast, x: Dynamic| -> R<f64> {
        let x = num(&x, "drain")?;
        Ok(a.0.borrow().stats.drain(x))
    });
    e.register_fn("energy_per_target", |a: &mut Cast, cap: Dynamic| -> R<()> {
        let cap = num(&cap, "target cap")?;
        let mut st = a.0.borrow_mut();
        let Some(per) = st.ability.cost_per_target else {
            return err(format!("{} lists no energy per target", st.ability.name));
        };
        if !(cap.is_finite() && cap >= 1.0) {
            return err("energy_per_target: the cap is at least 1".into());
        }
        let energy = st.stats.cost(per);
        st.out.casting.per_target = Some(PerTarget { energy, cap: cap as u32 });
        st.out.cost = Some(0.0);
        Ok(())
    });
    e.register_fn("heat", |a: &mut Cast, m: rhai::Map| -> R<()> {
        let j = to_json(&Dynamic::from_map(m), "heat")?;
        let h: HeatChange = serde_json::from_value(j).map_err(|x| format!("heat: {x}"))?;
        if !(0.0..=1.0).contains(&h.take) || !h.rate.is_finite() {
            return err("heat: take is a fraction from 0 to 1 and rate a number".into());
        }
        a.0.borrow_mut().out.casting.heat = Some(h);
        Ok(())
    });
    e.register_fn("sacrifice", |a: &mut Cast, m: rhai::Map| -> R<()> {
        let j = to_json(&Dynamic::from_map(m), "sacrifice")?;
        let x: Sacrifice = serde_json::from_value(j).map_err(|x| format!("sacrifice: {x}"))?;
        if !(x.base >= 0.0 && x.per_shield >= 0.0 && x.max > 0.0) {
            return err("sacrifice: base and per_shield are 0 or more, max above 0".into());
        }
        a.0.borrow_mut().out.casting.sacrifice = Some(x);
        Ok(())
    });
    e.register_fn("wall", |a: &mut Cast, m: rhai::Map| -> R<()> {
        let j = to_json(&Dynamic::from_map(m), "wall")?;
        let w: Wall = serde_json::from_value(j).map_err(|x| format!("wall: {x}"))?;
        if !(w.width > 0.0 && w.distance > 0.0) {
            return err("wall: width and distance must be above 0".into());
        }
        a.0.borrow_mut().out.casting.wall = Some(w);
        Ok(())
    });
    e.register_fn("extra_hit", |a: &mut Cast, m: rhai::Map| -> R<()> { a.extra_hit(m) });
    e.register_fn("rule", |a: &mut Cast, id: &str| -> R<()> {
        match rules::rule(id) {
            Some(r) => {
                a.0.borrow_mut().out.rules.push(r.id);
                Ok(())
            }
            None => err(format!("no mechanics rule {id:?}")),
        }
    });
    e.register_fn("note", |a: &mut Cast, text: &str| {
        a.0.borrow_mut().out.notes.push(text.to_string());
    });
    e
}

/// Compiles a script and checks it defines `on_cast(a)`.
fn compile(e: &Engine, source: &str) -> Result<AST, String> {
    let ast = e.compile(source).map_err(|x| format!("does not compile: {x}"))?;
    if !ast.iter_functions().any(|f| f.name == "on_cast" && f.params.len() == 1) {
        return Err("defines no `fn on_cast(a)`".into());
    }
    Ok(ast)
}

/// Runs `on_cast` and turns what it recorded into a `CastOutcome`.
fn run(e: &Engine, ast: &AST, slot: &SlotAbility, stats: &FrameStats) -> Result<CastOutcome, String> {
    let cast = Cast(Rc::new(RefCell::new(State {
        ability: slot.ability.clone(),
        helminth: slot.helminth,
        variant: slot.variant.clone(),
        stats: stats.clone(),
        out: Out::default(),
    })));
    let _ = e
        .call_fn::<Dynamic>(&mut Scope::new(), ast, "on_cast", (cast.clone(),))
        .map_err(|x| format!("{}: {x}", slot.ability.name))?;
    let st = cast.0.borrow();
    let a = &st.ability;
    let o = &st.out;
    let mut rules_used = o.rules.clone();
    rules_used.push("frame.cast_time");
    let mut notes = o.notes.clone();
    let drain = match &o.channel {
        Some(_) if o.weapon_attack.is_some() => None,
        Some(_) => match o.drain_base.or(a.drain) {
            Some(d) => Some(stats.drain(d)),
            None => return Err(format!("{} is scripted as channelled but its article lists no energy drain", a.name)),
        },
        None => None,
    };
    if drain.is_some() {
        rules_used.push("frame.channel");
    }
    let cost = match o.cost.or(a.cost) {
        Some(c) => stats.cost(c),
        None => {
            notes.push("its article lists no energy cost; casting is free here".into());
            0.0
        }
    };
    if slot.helminth && a.values.iter().all(|v| v.helminth.is_none()) {
        notes.push("Helminth version: its article states no reduced values; using the original ones".into());
    }
    let effects = o
        .effects
        .iter()
        .map(|(b, s)| TimedBuff { buff: b.clone(), duration: if *s <= 0.0 { f64::INFINITY } else { *s } })
        .collect::<Vec<_>>();
    if drain.is_none() && !o.placed && effects.iter().any(|e| e.duration.is_infinite()) {
        return Err(format!("{}: a buff with no duration needs a channel or placed()", a.name));
    }
    if o.placed {
        rules_used.push("frame.placed");
    }
    if !o.enemy.is_empty() {
        rules_used.push("ability.marks_at_cast");
        rules_used.push("ability.status");
    }
    if !o.defense.is_empty() {
        rules_used.push("ability.defense");
    }
    Ok(CastOutcome {
        ability: match slot.variant.as_deref() {
            Some(v) if !v.is_empty() => format!("{} ({v})", a.name),
            _ => a.name.clone(),
        },
        helminth: slot.helminth,
        cost,
        drain,
        cast_time: o.cast_time.unwrap_or(1.0) / (1.0 + stats.casting_speed).max(0.05),
        effects,
        refreshable: o.refreshable,
        exalted_weapon: o.channel.clone().filter(|w| !w.is_empty()),
        energy_multiplier: o.energy_multiplier,
        placed: o.placed,
        enemy: o.enemy.clone(),
        defense: o.defense.clone(),
        grows: o.grows.clone(),
        weapon_attack: o.weapon_attack,
        casting: o.casting.clone(),
        rules: rules_used,
        notes,
    })
}

/// The scripts in use: built-ins, overridden by promoted ones.
pub struct Scripts {
    engine: Engine,
    sources: BTreeMap<String, (String, Origin)>,
    asts: RefCell<BTreeMap<String, AST>>,
}

impl Default for Scripts {
    fn default() -> Self {
        Self::new(BTreeMap::new())
    }
}

impl Scripts {
    /// `promoted`: ability name -> source, from the database.
    pub fn new(promoted: BTreeMap<String, String>) -> Self {
        let mut sources: BTreeMap<String, (String, Origin)> =
            BUILTIN.iter().map(|(k, s)| (k.to_string(), (s.to_string(), Origin::Builtin))).collect();
        for (name, src) in promoted {
            sources.insert(key(&name), (src, Origin::Promoted));
        }
        Scripts { engine: engine(), sources, asts: RefCell::new(BTreeMap::new()) }
    }

    pub fn source(&self, ability: &str) -> Option<(&str, Origin)> {
        self.sources.get(&key(ability)).map(|(s, o)| (s.as_str(), *o))
    }

    /// Abilities with a script, and where each comes from.
    pub fn list(&self) -> Vec<(String, Origin)> {
        self.sources.iter().map(|(k, (_, o))| (k.clone(), *o)).collect()
    }

    pub fn cast(&self, slot: &SlotAbility, stats: &FrameStats) -> Result<CastOutcome, String> {
        let k = key(&slot.ability.name);
        let Some((src, _)) = self.sources.get(&k) else {
            return Err(format!(
                "{} has no script yet; write one with draft_script (see the script API in its description)",
                slot.ability.name
            ));
        };
        if !self.asts.borrow().contains_key(&k) {
            let ast = compile(&self.engine, src).map_err(|e| format!("script for {}: {e}", slot.ability.name))?;
            self.asts.borrow_mut().insert(k.clone(), ast);
        }
        let asts = self.asts.borrow();
        run(&self.engine, &asts[&k], slot, stats)
    }
}

/// A script's check before it can be promoted.
#[derive(Debug, Clone, Serialize)]
pub struct Validation {
    pub ok: bool,
    pub errors: Vec<String>,
    /// The cast at a few stat setups: label -> outcome.
    pub samples: Vec<(String, Option<CastOutcome>)>,
}

/// Compiles the script and runs it for the ability at plain stats, a
/// strength/duration build, a negative-duration build and, for Helminth
/// abilities, subsumed.
pub fn validate(source: &str, ability: &Ability) -> Validation {
    let e = engine();
    let mut v = Validation { ok: true, errors: Vec::new(), samples: Vec::new() };
    let ast = match compile(&e, source) {
        Ok(a) => a,
        Err(x) => {
            v.ok = false;
            v.errors.push(x);
            return v;
        }
    };
    let stats = |s: f64, d: f64, r: f64, eff: f64| FrameStats {
        strength: s,
        duration: d,
        range: r,
        efficiency: eff,
        casting_speed: 0.0,
        energy_max: 300.0,
        health: 0.0,
        shield: 0.0,
        armor: 0.0,
        base_health: 0.0,
        base_shield: 0.0,
        base_armor: 0.0,
        battery: wf_engine::frame::GAUSS_BATTERY,
        energy_regen: 0.0,
        sources: vec![],
        slot_strength: [0.0; 4],
        health_regen: 0.0,
        fixed_gate: None,
        adaptation: None,
        orbs: Default::default(),
    };
    let mut setups = vec![
        ("100% stats".to_string(), stats(1.0, 1.0, 1.0, 1.0), false),
        ("strength 250%, duration 150%, efficiency 130%".to_string(), stats(2.5, 1.5, 1.0, 1.3), false),
        ("duration 30%, range 34%".to_string(), stats(1.0, 0.3, 0.34, 1.0), false),
    ];
    if ability.subsumable {
        setups.push(("Helminth, 100% stats".into(), stats(1.0, 1.0, 1.0, 1.0), true));
    }
    for (label, st, helminth) in setups {
        let slot = SlotAbility { ability: ability.clone(), helminth, variant: None };
        match run(&e, &ast, &slot, &st) {
            Ok(o) => {
                for b in &o.effects {
                    if !b.buff.value.is_finite() {
                        v.errors.push(format!("{label}: a buff value is not a number"));
                    }
                }
                v.samples.push((label, Some(o)));
            }
            Err(x) => {
                v.errors.push(format!("{label}: {x}"));
                v.samples.push((label, None));
            }
        }
    }
    v.ok = v.errors.is_empty();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_core::AbilityValue;
    use wf_engine::BuffKind;

    fn val(label: &str, scaling: Scaling, ranks: &[f64], unit: &str) -> AbilityValue {
        AbilityValue {
            upper: None,
            counts: None,
            label: label.into(),
            scaling,
            ranks: ranks.to_vec(),
            unit: unit.into(),
            helminth: None,
            raw: String::new(),
        }
    }

    fn roar() -> Ability {
        let mut s = val("", Scaling::Strength, &[10.0, 15.0, 25.0, 50.0], "%");
        s.helminth = Some(vec![2.0, 9.0, 15.0, 30.0]);
        Ability {
            name: "Roar".into(),
            frame: Some("Rhino".into()),
            cost: Some(75.0),
            drain: None,
            cost_per_target: None,
            channelled: false,
            subsumable: true,
            values: vec![s, val("", Scaling::Duration, &[30.0], "s"), val("", Scaling::Range, &[25.0], "m")],
            source: "Roar@1".into(),
            notes: vec![],
            unparsed: vec![],
        }
    }

    fn stats(s: f64, d: f64, eff: f64) -> FrameStats {
        FrameStats {
            strength: s,
            duration: d,
            range: 1.0,
            efficiency: eff,
            casting_speed: 0.0,
            energy_max: 150.0,
            health: 0.0,
            shield: 0.0,
            armor: 0.0,
            base_health: 0.0,
            base_shield: 0.0,
            base_armor: 0.0,
            battery: wf_engine::frame::GAUSS_BATTERY,
            energy_regen: 0.0,
            sources: vec![],
            slot_strength: [0.0; 4],
            health_regen: 0.0,
            fixed_gate: None,
            adaptation: None,
            orbs: Default::default(),
        }
    }

    #[test]
    fn keys() {
        assert_eq!(key("Xata's Whisper"), "xatas_whisper");
        assert_eq!(key("Shooting Gallery"), "shooting_gallery");
    }

    #[test]
    fn builtin_roar_scales_and_uses_helminth_values() {
        let sc = Scripts::default();
        let own =
            sc.cast(&SlotAbility { ability: roar(), helminth: false, variant: None }, &stats(2.0, 1.5, 1.3)).unwrap();
        assert_eq!(own.effects.len(), 1);
        assert!(matches!(own.effects[0].buff.kind, BuffKind::Faction));
        assert!((own.effects[0].buff.value - 1.0).abs() < 1e-12); // 50% × 200%
        assert!((own.effects[0].duration - 45.0).abs() < 1e-12);
        assert!((own.cost - 52.5).abs() < 1e-12); // 75 × 0.7
        assert!(own.rules.contains(&"ability.roar"));
        let sub =
            sc.cast(&SlotAbility { ability: roar(), helminth: true, variant: None }, &stats(2.0, 1.0, 1.0)).unwrap();
        assert!((sub.effects[0].buff.value - 0.6).abs() < 1e-12); // 30% × 200%
    }

    /// ability.null_star_defense: 90% cap, 75% through the Helminth.
    #[test]
    fn null_star_caps_lower_through_the_helminth() {
        let ns = Ability {
            name: "Null Star".into(),
            frame: Some("Nova".into()),
            cost: Some(25.0),
            drain: None,
            cost_per_target: None,
            channelled: false,
            subsumable: true,
            values: vec![
                val("Blast damage", Scaling::Strength, &[150.0, 200.0, 250.0, 300.0], ""),
                val("damage reduction per particle", Scaling::Strength, &[5.0], "%"),
                val("particles", Scaling::Duration, &[12.0], ""),
                val("attack interval", Scaling::None, &[1.0], "s"),
                val("attack radius", Scaling::Range, &[10.0], "m"),
                val("damage reduction cap", Scaling::None, &[90.0], "%"),
                val("Blast status chance", Scaling::None, &[100.0], "%"),
            ],
            source: "Null Star@2821512".into(),
            notes: vec![],
            unparsed: vec![],
        };
        let sc = Scripts::default();
        let cap = |helminth| {
            sc.cast(&SlotAbility { ability: ns.clone(), helminth, variant: None }, &stats(1.0, 1.0, 1.0))
                .unwrap()
                .defense[0]
                .cap
        };
        assert_eq!((cap(false), cap(true)), (Some(0.9), Some(0.75)));
    }

    #[test]
    fn nourish_energy_bonus_scales_only_above_one() {
        // Helminth Nourish at 264% strength: 1 + 0.6 × 2.64 (article formula).
        let mut mult = val("energy multiplier", Scaling::Strength, &[1.5, 1.65, 1.8, 2.0], "x");
        mult.helminth = Some(vec![1.3, 1.39, 1.48, 1.6]);
        let mut viral = val("Viral damage buff", Scaling::Strength, &[40.0, 50.0, 60.0, 75.0], "%");
        viral.helminth = Some(vec![24.0, 30.0, 36.0, 45.0]);
        let nourish = Ability {
            name: "Nourish".into(),
            frame: Some("Grendel".into()),
            cost: Some(50.0),
            drain: None,
            cost_per_target: None,
            channelled: false,
            subsumable: true,
            values: vec![mult, viral, val("buff duration", Scaling::Duration, &[10.0, 15.0, 20.0, 25.0], "s")],
            source: "Nourish@1".into(),
            notes: vec![],
            unparsed: vec![],
        };
        let o = Scripts::default()
            .cast(&SlotAbility { ability: nourish, helminth: true, variant: None }, &stats(2.64, 1.0, 1.0))
            .unwrap();
        let (m, d) = o.energy_multiplier.unwrap();
        assert!((m - 2.584).abs() < 1e-9 && (d - 25.0).abs() < 1e-9, "{m} {d}");
        assert!((o.effects[0].buff.value - 0.45 * 2.64).abs() < 1e-9);
        assert!(o.refreshable);
    }

    #[test]
    fn enemy_effects_from_maps() {
        let src = r#"fn on_cast(a) {
            a.mark(#{ seconds: 10, radius: a.value("range"), vulnerability: 1.0,
                      explosion: #{ type: "blast", damage: 800.0 * a.strength, radius: 10, falloff: 0.6 } });
            a.pulse(#{ hit: #{ type: "Electricity", damage: 10 }, every: 3, targets: 5.0, radius: 15, seconds: 30 });
        }"#;
        let mut a = roar();
        a.values.push(val("", Scaling::Range, &[25.0], "m"));
        let v = validate(src, &a);
        assert!(v.ok, "{:?}", v.errors);
        let o = v.samples[1].1.as_ref().unwrap();
        let EnemyEffect::Mark(m) = &o.enemy[0] else { panic!("{:?}", o.enemy) };
        let x = m.explosion.as_ref().unwrap();
        assert_eq!((x.damage_type.clone(), x.damage), (DamageType::Blast, 2000.0));
        assert!(matches!(o.enemy[1], EnemyEffect::Pulse { targets: 5, .. }));
        let bad = validate("fn on_cast(a) { a.mark(#{ seconds: 5, radius: 3, typo: 1 }); }", &a);
        assert!(bad.errors[0].contains("typo"), "{:?}", bad.errors);
        let bad = validate("fn on_cast(a) { a.strike(#{ hits: [#{ type: \"Plasma\", damage: 1 }], radius: 3 }); }", &a);
        assert!(bad.errors[0].contains("Plasma"), "{:?}", bad.errors);
    }

    #[test]
    fn defense_from_maps_is_checked() {
        let src = r#"fn on_cast(a) {
            a.defense(#{ charges: 5, per_charge: 0.05 * a.strength, cap: 0.9, charge_every: 1, radius: 10 });
        }"#;
        let v = validate(src, &roar());
        assert!(v.ok, "{:?}", v.errors);
        let o = v.samples[1].1.as_ref().unwrap();
        assert_eq!(o.defense[0].charges, 5);
        // 5% × 250% per particle, five of them: 62.5%, under the cap; 0.9 caps more.
        assert!((o.defense[0].reduction(0.0, 5) - 0.625).abs() < 1e-12);
        assert!((o.defense[0].reduction(0.0, 10) - 0.9).abs() < 1e-12);
        assert!(o.rules.contains(&"ability.defense"));
        for bad in [
            "a.defense(#{ cap: 1.5 })",
            "a.defense(#{ damage_reduction: -0.1 })",
            "a.defense(#{ seconds: 0 })",
            "a.defense(#{ charges: 3, charge_every: 1 })",
            "a.defense(#{ typo: 1 })",
        ] {
            let v = validate(&format!("fn on_cast(a) {{ {bad}; }}"), &roar());
            assert!(!v.ok, "{bad} passed");
        }
    }

    #[test]
    fn every_builtin_compiles() {
        let e = engine();
        for (k, src) in BUILTIN {
            compile(&e, src).unwrap_or_else(|x| panic!("{k}: {x}"));
        }
    }

    #[test]
    fn validation_reports_bad_labels_and_kinds() {
        let v = validate("fn on_cast(a) { a.buff(\"faction\", a.value(\"nope\"), 10); }", &roar());
        assert!(!v.ok);
        assert!(v.errors[0].contains("has no value \"nope\""), "{:?}", v.errors);
        let v = validate("fn on_cast(a) { a.buff(\"sparkles\", 1, 10); }", &roar());
        assert!(v.errors[0].contains("buff kind"), "{:?}", v.errors);
        let v = validate("fn cast(a) {}", &roar());
        assert!(v.errors[0].contains("on_cast"));
        let v =
            validate("fn on_cast(a) { a.buff(\"faction\", a.value(\"strength\"), a.value(\"duration\")); }", &roar());
        assert!(v.ok, "{:?}", v.errors);
        assert_eq!(v.samples.len(), 4);
    }

    #[test]
    fn scripts_cannot_loop_forever_or_import() {
        let v = validate("fn on_cast(a) { loop { } }", &roar());
        assert!(!v.ok);
        let v = validate("import \"x\" as y; fn on_cast(a) {}", &roar());
        assert!(!v.ok);
    }

    /// Kinetic Plating@2821439's worked example: rank 3, 100% Strength,
    /// battery at 80% gives 20% + (100% - 20%) x 80% = 84% reduction.
    #[test]
    fn kinetic_plating_follows_the_battery() {
        let mut dr = val("damage reduction", Scaling::Strength, &[14.0, 16.0, 18.0, 20.0], "%");
        dr.upper = Some(vec![70.0, 80.0, 90.0, 100.0]);
        let plating = Ability {
            name: "Kinetic Plating".into(),
            frame: Some("Gauss".into()),
            cost: Some(50.0),
            drain: None,
            cost_per_target: None,
            channelled: false,
            subsumable: false,
            values: vec![
                dr,
                val("duration", Scaling::Duration, &[15.0, 20.0, 25.0, 30.0], "s"),
                val("damage reduction cap at empty battery", Scaling::None, &[50.0], "%"),
                val("damage reduction cap at full battery", Scaling::None, &[100.0], "%"),
            ],
            source: "Kinetic Plating@2821439".into(),
            notes: vec![],
            unparsed: vec![],
        };
        let sc = Scripts::default();
        let slot = SlotAbility { ability: plating, helminth: false, variant: None };
        let at = |strength: f64, battery: f64| {
            let st = FrameStats { battery, ..stats(strength, 1.0, 1.0) };
            sc.cast(&slot, &st).unwrap().defense[0].damage_reduction
        };
        assert!((at(1.0, 0.8) - 0.84).abs() < 1e-9);
        // The minimum stops at 50% and the maximum at 100%, however strong.
        assert!((at(3.0, 0.0) - 0.5).abs() < 1e-9);
        assert!((at(3.0, 1.0) - 1.0).abs() < 1e-9);
        // The default battery (75%).
        assert!((at(1.0, wf_engine::frame::GAUSS_BATTERY) - 0.8).abs() < 1e-9);
    }
}
