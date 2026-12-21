//! The damage engine. Milestone 2: the single-hit calculator.
//!
//! Pure computation over `wf_core` data, no I/O. Every result lists the
//! mechanics rules it used (see [`rules`]), with assumptions spelled out.

pub mod build;
pub mod calc;
pub mod condition;
pub mod elements;
pub mod exalted;
pub mod quant;
pub mod resolve;
pub mod rules;
pub mod target;

pub use build::{AttackRef, Buff, BuffKind, Build, BuildMod, CustomMod};
pub use calc::{calculate, HitReport, ResolvedMod};
pub use resolve::{resolve, Catalog, Resolved};
pub use target::{Location, Part, Statuses, Target};

/// Resolves a build against a catalog and calculates one hit.
pub fn calculate_build(catalog: &dyn Catalog, build: &Build, target: &Target) -> Result<HitReport, String> {
    let r = resolve(catalog, build)?;
    let mut report = calculate(&r.weapon, r.attack(), &r.mods, build, target);
    report.notes.splice(0..0, r.notes);
    Ok(report)
}
