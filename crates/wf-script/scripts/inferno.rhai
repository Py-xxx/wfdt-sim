// Inferno (Ember). Meteors on enemies in front within range (Impact and
// Heat, sure Heat proc), then rings of fire burning them each second
// (Inferno@2821423). It costs 0 plus 10 energy per enemy, for at most 10.
fn on_cast(a) {
    a.rule("ability.inferno");
    a.energy_cost(a.cost_per_target * a.raw("target cap for determining energy cost"));
    let r = a.value("targeting radius");
    let d = a.value("Impact and Heat meteorite damage") / 2.0;
    a.strike(#{ hits: [#{ type: "Impact", damage: d }, #{ type: "Heat", damage: d }], radius: r, procs: true });
    a.pulse(#{
        // "350 - 700": the bottom of the range is the ring at no heat.
        hit: #{ type: "Heat", damage: a.value("Heat ring damage per second") },
        every: 1.0, targets: 1000, radius: r, seconds: a.value("ring duration"),
        status_chance: a.raw("Heat status chance on Ring of Fire"),
    });
    a.note("every enemy within range is hit (the 67.5° cone is not modelled), and the cost is taken as 10 enemies' worth");
}
