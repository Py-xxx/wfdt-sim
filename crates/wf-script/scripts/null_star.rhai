// Null Star (Nova; Helminth). One particle attacks an enemy in range each
// second until the particles run out; each particle left gives damage
// reduction.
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
    a.rule("ability.null_star_defense");
    a.defense(#{
        charges: n,
        per_charge: a.value("damage reduction per particle"),
        // Through the Helminth the cap is 75% (Null Star article).
        cap: if a.helminth { 0.75 } else { a.raw("damage reduction cap") },
        charge_every: every,
        radius: a.value("attack radius"),
    });
}
