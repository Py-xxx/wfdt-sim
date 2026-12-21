// Molecular Prime (Nova). The wave starts 5 m out and grows 5 m/s for the
// wave duration; primed enemies take +100% damage and explode on death.
fn on_cast(a) {
    a.rule("ability.molecular_prime");
    a.rule("ability.explosion_mods");
    let start = a.raw("starting wave radius");
    let speed = a.raw("wave speed");
    a.mark(#{
        seconds: a.value("prime duration"),
        radius: start + speed * a.value("wave duration"),
        wave_start: start,
        wave_speed: speed,
        vulnerability: a.raw("Damage Vulnerability"),
        explosion: #{
            type: "Blast",
            damage: a.value("explosion Blast damage"),
            radius: a.value("explosion radius"),
            falloff: 0.6,
            status_chance: a.raw("Blast status chance"),
        },
    });
    a.note("the slow or speed-up of enemy actions is not simulated");
}
