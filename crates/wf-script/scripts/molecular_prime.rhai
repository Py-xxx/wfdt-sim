// Molecular Prime (Nova). The wave starts 5 m out and grows 5 m/s for the
// wave duration; primed enemies take +100% damage, are slowed (movement and
// attacks) and explode on death. Cast again when a new wave arrives.
fn on_cast(a) {
    a.rule("ability.molecular_prime");
    a.rule("ability.explosion_mods");
    let start = a.raw("starting wave radius");
    let speed = a.raw("wave speed");
    let slow = a.value("slow/speed-up");
    let cap = a.raw("slow/speed cap");
    if slow > cap {
        slow = cap;
    }
    a.mark(#{
        seconds: a.value("prime duration"),
        radius: start + speed * a.value("wave duration"),
        wave_start: start,
        wave_speed: speed,
        vulnerability: a.raw("Damage Vulnerability"),
        slow: slow,
        // Re-primed when a new wave walks in (ability.recast_wave).
        recast_wave: true,
        explosion: #{
            type: "Blast",
            damage: a.value("explosion Blast damage"),
            radius: a.value("explosion radius"),
            falloff: 0.6,
            status_chance: a.raw("Blast status chance"),
        },
    });
    a.rule("ability.slow");
    a.rule("ability.recast_wave");
}
