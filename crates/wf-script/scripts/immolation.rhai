// Immolation (Ember). Damage reduction that rises with heat: at full heat
// min(90%, 85% x Strength) (Immolation@2823544).
fn on_cast(a) {
    a.rule("ability.immolation");
    let dr = 0.85 * a.strength;
    if dr > 0.9 { dr = 0.9; }
    a.defense(#{ seconds: 1000000, damage_reduction: dr });
    a.note("full heat is assumed from the start; heat build-up and the rising energy drain at full heat are not modelled");
}
