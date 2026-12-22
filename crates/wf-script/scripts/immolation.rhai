// Immolation (Ember). Damage reduction that rises with heat: at full heat
// the top of its range times Strength, at most the top of its cap range
// (Immolation@2823544: 40-85%, capped 50-90%).
fn on_cast(a) {
    a.rule("ability.immolation");
    let dr = a.upper("damage reduction");
    let cap = a.raw_upper("damage reduction cap");
    if dr > cap { dr = cap; }
    a.defense(#{ seconds: 1000000, damage_reduction: dr });
    a.note("full heat is assumed from the start; heat build-up and the rising energy drain at full heat are not modelled");
}
