//! Importers: DE's Public Export and the WARFRAME wiki Lua data modules,
//! merged into `wf_core` records with per-field provenance.

pub mod export;
pub mod fetch;
pub mod merge;
pub mod modtext;
pub mod sync;
pub mod value;
pub mod wiki;

pub use fetch::{Fetcher, HttpFetcher};
pub use sync::{merge_all, sync, ImportReport, SyncOptions, SyncOutcome};
