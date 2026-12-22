// Defy (Wukong). Invulnerable while taunting; then armor of 1.5x (x Strength)
// the damage stopped, at least 100 and at most 1,500, and a staff spin
// (Defy@2821612). See ability.defy_parts for what is simplified.
fn on_cast(a) {
    a.rule("ability.defy");
    a.rule("ability.defy_parts");
    let inv = a.value("invulnerability duration");
    a.defense(#{ invulnerable: inv, seconds: inv });
    a.grow(#{
        buff: "armor_points",
        base: a.raw("AP min. armor bonus"),
        per_absorbed: a.value("armor multiplier"),
        cap: a.raw("AP armor bonus cap"),
        collect: inv,
        seconds: a.value("armor duration"),
    });
    a.strike(#{ hits: [#{ type: "Impact", damage: a.raw("minimum damage") }], radius: a.value("staff swing radius") });
}
