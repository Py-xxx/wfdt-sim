// Prism (Mirage). Lasers hit up to 20 enemies within range every 0.5 s for
// 12 s; every hit adds +25% to all later hits; enemies nearby are blinded
// (Prism@2821504).
fn on_cast(a) {
    a.rule("ability.prism");
    a.rule("ability.disarm");
    let s = a.value("prism duration");
    a.pulse(#{
        hit: #{ type: "Radiation", damage: a.value("Radiation damage") },
        every: a.raw("time between damage ticks"),
        targets: a.raw("lasers"),
        radius: a.value("laser target seeking range"),
        seconds: s,
        ramp: a.raw("damage bonus per hit"),
    });
    a.mark(#{ seconds: a.value("blind duration"), radius: a.value("blind radius"), disarm: true });
    a.note("the prism stays where it is cast (its 5 m/s travel is not modelled); its energy drain is not used");
}
