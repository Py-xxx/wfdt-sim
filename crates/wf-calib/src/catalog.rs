//! The engine's lookup traits over the SQLite store, shared by the CLI and
//! the MCP server: weapons, mods, enemies, Warframes, abilities and their
//! scripts (built-in, or promoted ones from the database).

use std::cell::OnceCell;
use wf_core::{Ability, Enemy, ItemId, Mod, Warframe, Weapon};
use wf_engine::frame::{CastOutcome, FrameStats, SlotAbility};
use wf_engine::Catalog;
use wf_script::Scripts;
use wf_sim::EnemyCatalog;
use wf_store::Store;

pub struct StoreCatalog<'a> {
    pub store: &'a Store,
    scripts: OnceCell<Scripts>,
}

impl<'a> StoreCatalog<'a> {
    pub fn new(store: &'a Store) -> Self {
        StoreCatalog { store, scripts: OnceCell::new() }
    }

    pub fn scripts(&self) -> &Scripts {
        self.scripts.get_or_init(|| Scripts::new(self.store.promoted_scripts().unwrap_or_default()))
    }
}

impl Catalog for StoreCatalog<'_> {
    fn weapons(&self, name: &str) -> Vec<Weapon> {
        match self.store.weapon(&ItemId::new(name)) {
            Ok(Some(w)) => vec![w],
            _ => self.store.weapons_named(name).unwrap_or_default(),
        }
    }
    fn mods(&self, name: &str) -> Vec<Mod> {
        match self.store.mod_by_id(&ItemId::new(name)) {
            Ok(Some(m)) => vec![m],
            _ => self.store.mods_named(name).unwrap_or_default(),
        }
    }
    fn companions(&self, name: &str) -> Vec<wf_core::Companion> {
        match self.store.companion(&ItemId::new(name)) {
            Ok(Some(c)) => vec![c],
            _ => self.store.companions_named(name).unwrap_or_default(),
        }
    }
    fn warframes(&self, name: &str) -> Vec<Warframe> {
        match self.store.warframe(&ItemId::new(name)) {
            Ok(Some(w)) => vec![w],
            _ => self.store.warframes_named(name).unwrap_or_default(),
        }
    }
    fn ability(&self, name: &str) -> Option<Ability> {
        self.store.ability(name).ok().flatten()
    }
    fn cast(&self, slot: &SlotAbility, stats: &FrameStats) -> Result<CastOutcome, String> {
        self.scripts().cast(slot, stats)
    }
}

impl EnemyCatalog for StoreCatalog<'_> {
    fn enemies(&self, name: &str) -> Vec<Enemy> {
        match self.store.enemy(&ItemId::new(name)) {
            Ok(Some(e)) => vec![e],
            _ => self.store.enemies_named(name).unwrap_or_default(),
        }
    }
    fn enemy_weapon(&self, name: &str) -> Option<Weapon> {
        // A gun with a fire rate (a melee weapon's timing is not its shots).
        self.store
            .weapons_named(name)
            .ok()?
            .into_iter()
            .find(|w| w.slot.value != wf_core::WeaponSlot::Melee && w.attacks.iter().any(|a| a.fire_rate.is_some()))
    }
}

impl wf_opt::OptCatalog for StoreCatalog<'_> {
    fn mods_of_type(&self, mod_type: &str) -> Vec<Mod> {
        self.store.mods_of_type(mod_type).unwrap_or_default()
    }
    fn subsumable_abilities(&self) -> Vec<String> {
        self.store.abilities().unwrap_or_default().into_iter().filter(|a| a.subsumable).map(|a| a.name).collect()
    }
    fn helminth_abilities(&self) -> Vec<String> {
        let s = self.scripts();
        self.subsumable_abilities().into_iter().filter(|a| s.source(a).is_some()).collect()
    }
}
