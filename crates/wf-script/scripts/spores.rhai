// Spores (Saryn). Spores on the nearest enemy; each deals the current
// Corrosive damage per second; it grows with every infected enemy and
// spreads when hosts die. Reset decay shrinks with Strength, decay with
// Duration, neither below 5% (Spores@2821548).
fn on_cast(a) {
    a.rule("ability.infection");
    let reset = 0.2 - 0.1 * (a.strength - 1.0);
    if reset < 0.05 { reset = 0.05; }
    if reset > 0.95 { reset = 0.95; }
    let decay = a.raw("damage decay rate") / a.duration;
    if decay < 0.05 { decay = 0.05; }
    if decay > 0.95 { decay = 0.95; }
    a.infect(#{
        type: "Corrosive",
        dps: a.value("initial damage"),
        growth: a.value("damage growth per enemy"),
        growth_cap: a.raw("damage growth enemy cap"),
        status_chance: a.value("Corrosive status chance"),
        spores: a.raw("initial spores"),
        range: a.value("cast range"),
        spread_radius: a.value("spread radius"),
        spread_max: a.raw("max spores per enemy via spread"),
        reset_decay: reset,
        decay: decay,
        decay_every: a.raw("damage decay interval"),
    });
    a.note("recasting on a live outbreak (and its 20% cost to the damage) is not modelled: Spores is cast again once no enemy is infected");
}
