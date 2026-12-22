// Shatter Shield (Mesa). Ranged damage reduction for its duration.
fn on_cast(a) {
    a.rule("ability.shatter_shield");
    a.refreshable();
    a.defense(#{
        seconds: a.value("duration"),
        damage_reduction: a.value("damage reduction"),
        cap: a.raw("damage reduction cap"),
        ranged_only: true,
    });
    a.note("reflected bullet damage is not simulated");
}
