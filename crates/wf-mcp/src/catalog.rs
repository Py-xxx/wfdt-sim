//! The engine's lookup traits over the SQLite store.

use wf_core::{Enemy, ItemId, Mod, Weapon};
use wf_engine::Catalog;
use wf_sim::EnemyCatalog;
use wf_store::Store;

pub struct StoreCatalog<'a>(pub &'a Store);

impl Catalog for StoreCatalog<'_> {
    fn weapons(&self, name: &str) -> Vec<Weapon> {
        match self.0.weapon(&ItemId::new(name)) {
            Ok(Some(w)) => vec![w],
            _ => self.0.weapons_named(name).unwrap_or_default(),
        }
    }
    fn mods(&self, name: &str) -> Vec<Mod> {
        match self.0.mod_by_id(&ItemId::new(name)) {
            Ok(Some(m)) => vec![m],
            _ => self.0.mods_named(name).unwrap_or_default(),
        }
    }
}

impl EnemyCatalog for StoreCatalog<'_> {
    fn enemies(&self, name: &str) -> Vec<Enemy> {
        match self.0.enemy(&ItemId::new(name)) {
            Ok(Some(e)) => vec![e],
            _ => self.0.enemies_named(name).unwrap_or_default(),
        }
    }
}

impl wf_opt::OptCatalog for StoreCatalog<'_> {
    fn mods_of_type(&self, mod_type: &str) -> Vec<Mod> {
        self.0.mods_of_type(mod_type).unwrap_or_default()
    }
}
