// Wrathful Advance (Kullervo; Helminth: lower values). Final critical chance
// for melee weapons, added after mods (Wrathful Advance@2821477). The
// teleport heavy attack is left out (ability.wrathful_advance_strike).
fn on_cast(a) {
    a.rule("ability.wrathful_advance");
    a.rule("ability.wrathful_advance_strike");
    a.buff("melee_crit_chance_flat", a.value("melee final critical chance"), a.value("melee crit buff duration"));
    a.refreshable();
}
