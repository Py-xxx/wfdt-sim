// Breach Surge (Wisp; Helminth). Blinded enemies release Radiation sparks
// when damaged (10%) or killed (100%).
fn on_cast(a) {
    a.rule("ability.breach_surge");
    a.rule("ability.spark_chain");
    a.rule("ability.disarm");
    a.refreshable();
    a.mark(#{
        seconds: a.value("blind duration"),
        radius: a.value("range"),
        disarm: true,
        sparks: #{
            chance: a.raw("spark chance on hit"),
            multiplier: a.value("damage multiplier"),
            type: "Radiation",
            crit_multiplier: a.raw("spark crit multiplier"),
            cap: a.raw("spark damage cap"),
            radius: a.raw("spark seek range"),
            status_chance: a.value("Radiation status chance"),
        },
    });
    a.note("casting on a Reservoir to double the range is not modelled");
}
