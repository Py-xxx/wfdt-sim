// Kinetic Plating (Gauss). Damage reduction from its minimum at an empty
// battery to its maximum at full, both x Strength and capped at 50% and 100%
// (Kinetic Plating@2821439). Applies to every damage type here
// (ability.kinetic_plating_types).
fn on_cast(a) {
    a.rule("ability.kinetic_plating");
    a.rule("ability.kinetic_plating_types");
    a.rule("realism.gauss_battery");
    let lo = a.value("damage reduction");
    let lo_cap = a.raw("damage reduction cap at empty battery");
    if lo > lo_cap { lo = lo_cap; }
    let hi = a.upper("damage reduction");
    let hi_cap = a.raw("damage reduction cap at full battery");
    if hi > hi_cap { hi = hi_cap; }
    a.defense(#{ seconds: a.value("duration"), damage_reduction: lo + (hi - lo) * a.battery, cap: hi });
}
