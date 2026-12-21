//! Importers: DE's Public Export and the WARFRAME wiki Lua data modules,
//! merged into `wf_core` records with per-field provenance.

pub mod abilities;
pub mod co;
pub mod export;
pub mod fetch;
pub mod merge;
pub use wf_core::modtext;
pub mod sync;
pub mod value;
pub mod wiki;

pub use fetch::{Fetcher, HttpFetcher};
pub use sync::{merge_all, sync, ImportReport, SyncOptions, SyncOutcome};
