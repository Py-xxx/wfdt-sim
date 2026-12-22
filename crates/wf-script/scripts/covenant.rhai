// Covenant (Harrow). Invulnerable while it gathers the damage it stops;
// then flat crit chance: 5% plus 1.5% per 100 damage (x Strength), capped
// at 50%, x4 on weak points up to 200% (Covenant@2821447).
fn on_cast(a) {
    a.rule("frame.cast_times");
    a.rule("ability.covenant");
    a.cast_time(3.0);
    let inv = a.value("invulnerability time");
    a.defense(#{ invulnerable: inv, seconds: inv });
    a.grow(#{
        buff: "crit_chance_flat",
        base: a.value("base critical chance"),
        per_absorbed: a.value("critical chance per 100 damage") / 100.0,
        cap: a.raw("bodyshot critical chance cap"),
        weak_point_multiplier: a.raw("weak point multiplier"),
        weak_point_cap: a.raw("weak point critical chance cap"),
        collect: inv,
        seconds: a.value("critical chance time"),
    });
}
