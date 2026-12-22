// Inferno (Ember). Meteors on enemies in front within range (Impact and
// Heat, sure Heat proc), then rings of fire burning them each second
// (Inferno@2821423). It costs 10 energy per enemy, at most 100.
fn on_cast(a) {
    a.rule("ability.inferno");
    a.energy_cost(100.0);
    let r = a.value("targeting radius");
    let d = a.value("Impact and Heat meteorite damage") / 2.0;
    a.strike(#{ hits: [#{ type: "Impact", damage: d }, #{ type: "Heat", damage: d }], radius: r, procs: true });
    a.pulse(#{
        // The importer misreads the ring range "350 - 700"; 350 is the rank-3
        // value at no heat (Inferno@2821423).
        hit: #{ type: "Heat", damage: 350.0 * a.strength },
        every: 1.0, targets: 1000, radius: r, seconds: a.value("ring duration"),
        status_chance: a.raw("Heat status chance on Ring of Fire"),
    });
    a.note("every enemy within range is hit (the 67.5° cone is not modelled), and the cost is taken as 10 enemies' worth");
}
