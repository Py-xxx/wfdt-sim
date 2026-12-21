// Null Star (Nova; Helminth). One particle attacks an enemy in range each
// second until the particles run out.
fn on_cast(a) {
    a.rule("ability.null_star");
    let n = a.value("particles").floor();
    let every = a.raw("attack interval");
    a.pulse(#{
        hit: #{ type: "Blast", damage: a.value("Blast damage") },
        every: every,
        targets: 1,
        radius: a.value("attack radius"),
        seconds: n * every + 0.5,
        count: n,
        status_chance: a.raw("Blast status chance"),
    });
    a.note("damage reduction per particle (defence) is not simulated");
}
