// Prismatic Gem (Citrine). Status chance and duration for the player, and a
// beam of Heat, Cold, Electricity and Toxin at whatever the weapon hits.
fn on_cast(a) {
    a.rule("ability.prismatic_gem");
    a.rule("ability.gem_aurora");
    a.refreshable();
    let d = a.value("gem duration");
    a.buff("status_chance", a.value("status chance"), d);
    a.buff("status_duration", a.value("status duration"), d);
    let x = a.value("Heat, Cold, Electricity, Toxin damage");
    a.beam(#{
        hits: [
            #{ type: "Heat", damage: x },
            #{ type: "Cold", damage: x },
            #{ type: "Electricity", damage: x },
            #{ type: "Toxin", damage: x },
        ],
        every: a.raw("retarget delay"),
        seconds: d,
        procs: true,
    });
}
