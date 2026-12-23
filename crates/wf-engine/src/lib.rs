//! The damage engine. Milestone 2: the single-hit calculator.
//!
//! Pure computation over `wf_core` data, no I/O. Every result lists the
//! mechanics rules it used (see [`rules`]), with assumptions spelled out.

pub mod build;
pub mod calc;
pub mod condition;
pub mod defense;
pub mod elements;
pub mod exalted;
pub mod frame;
pub mod pet;
pub mod precept;
pub mod quant;
pub mod resolve;
pub mod rules;
pub mod target;

pub use build::{AttackRef, Buff, BuffKind, Build, BuildMod, CompanionBuild, CustomMod, Loadout};
pub use calc::{calculate, HitReport, ResolvedMod};
pub use frame::{
    Adaptation, CastMode, CastOutcome, CastPlan, FrameBuild, FrameStats, HelminthSwap, ResolvedFrame, SlotAbility,
    TimedBuff,
};
pub use resolve::{resolve, Catalog, Resolved, ResolvedCompanion};
pub use target::{Location, Part, Statuses, Target};

/// Resolves a build against a catalog and calculates one hit.
pub fn calculate_build(catalog: &dyn Catalog, build: &Build, target: &Target) -> Result<HitReport, String> {
    let r = resolve(catalog, build)?;
    let mut notes = r.notes.clone();
    let build = match &r.frame {
        Some(rf) => {
            let names: Vec<&str> =
                rf.outcomes.iter().filter(|o| !o.effects.is_empty()).map(|o| o.ability.as_str()).collect();
            if !names.is_empty() {
                notes.push(format!("one hit with {} active; the simulator times casts and energy", names.join(", ")));
            }
            frame::with_frame(build, rf, |_| true)
        }
        None => build.clone(),
    };
    let mut report = calculate(&r.weapon, r.attack(), &r.mods, &build, target);
    if !r.frame_rules.is_empty() {
        let ids: Vec<&str> = report.rules.used.iter().copied().chain(r.frame_rules.iter().copied()).collect();
        report.rules = rules::report_for(ids, &build.assume);
    }
    report.notes.splice(0..0, notes);
    Ok(report)
}
