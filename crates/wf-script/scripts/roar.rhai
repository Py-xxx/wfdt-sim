// Roar (Rhino; Helminth: reduced bonus). Faction damage for all weapons.
fn on_cast(a) {
    a.rule("ability.roar");
    a.buff("faction", a.value("strength"), a.value("duration"));
}
