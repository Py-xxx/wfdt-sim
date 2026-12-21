//! Core data types for the Warframe build simulator. Pure data, no I/O:
//! every other crate (store, importer, later the engine and MCP server)
//! builds on these.

pub mod enums;
pub mod mods;
pub mod num;
pub mod source;
pub mod warframe;
pub mod weapon;

pub use enums::*;
pub use mods::*;
pub use source::*;
pub use warframe::*;
pub use weapon::*;
