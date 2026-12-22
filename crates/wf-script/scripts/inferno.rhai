// Inferno (Ember). Meteors on every enemy in a 67.5 degree cone within
// range (Impact and Heat, sure Heat proc), each ringed by fire that burns
// every enemy within 8 m each second and spreads to enemies near it; rings
// gain up to +100% with Immolation's heat at the cast. It costs 10 energy
// per enemy hit, for at most 10, and adds 3%/s to Immolation's heat rate
// (Inferno@2821423, Immolation@2823544).
fn on_cast(a) {
    a.rule("ability.inferno");
    a.rule("ability.inferno_rings");
    a.energy_per_target(a.raw("target cap for determining energy cost"));
    a.heat(#{ rate: 0.03 });
    let r = a.value("targeting radius");
    let s = a.value("ring duration");
    let d = a.value("Impact and Heat meteorite damage") / 2.0;
    a.strike(#{ hits: [#{ type: "Impact", damage: d }, #{ type: "Heat", damage: d }], radius: r, procs: true, cone: 67.5 });
    a.mark(#{ seconds: s, radius: r, cone: 67.5, spread: 8.0 });
    a.pulse(#{
        // "350 - 700": the bottom of the range is the ring at no heat.
        hit: #{ type: "Heat", damage: a.value("Heat ring damage per second") },
        every: 1.0, targets: 1000, radius: r, seconds: s,
        status_chance: a.raw("Heat status chance on Ring of Fire"),
        around_marked: 8.0, heat_bonus: 1.0,
    });
}
