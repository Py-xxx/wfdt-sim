// Iron Skin (Rhino; Helminth). Overguard from base and armor, scaled by
// Strength, and a moment of invulnerability.
fn on_cast(a) {
    a.rule("ability.iron_skin");
    a.defense(#{
        overguard: (a.raw("base Overguard") + 2.5 * a.armor) * a.strength,
        invulnerable: a.raw("invulnerability duration"),
        seconds: 1000000,
    });
    a.note("Overguard lasts until broken; recasting while it is up is not modelled");
}
