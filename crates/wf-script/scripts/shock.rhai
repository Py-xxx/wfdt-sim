// Shock (Volt). An arc that hits a target and chains to more, each with a
// sure Electricity proc (Shock@2821594).
fn on_cast(a) {
    a.one_handed();
    a.rule("ability.shock");
    a.pulse(#{
        hit: #{ type: "Electricity", damage: a.value("Electricity damage") },
        every: 0.1, targets: 1 + a.raw("chain links"), radius: 30.0, seconds: 0.2, count: 1,
        status_chance: 1.0,
    });
    a.note("the chain hits the nearest enemies within 30 m");
}
