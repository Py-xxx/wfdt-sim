// Immolation (Ember). Damage reduction that builds with heat: from
// min(50%, 40% x Strength) at no heat to min(90%, 85% x Strength) at full
// heat; heat rises 0.5% of the bar per second, and at full heat the energy
// drain grows by 0.4 energy/s every second, uncapped (Immolation@2823544).
fn on_cast(a) {
    a.rule("ability.immolation");
    let lo = a.value("damage reduction");
    if lo > a.raw("damage reduction cap") { lo = a.raw("damage reduction cap"); }
    let hi = a.upper("damage reduction");
    if hi > a.raw_upper("damage reduction cap") { hi = a.raw_upper("damage reduction cap"); }
    a.defense(#{
        seconds: 1000000,
        damage_reduction: lo,
        heat_reduction: hi,
        heat_rate: a.raw("minimum heat generation") / 100.0,
        heat_drain: a.drain(0.4),
    });
    a.note("Fire Blast's lower cost and larger armor strip at high heat are not modelled");
}
