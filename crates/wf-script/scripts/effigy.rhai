// Effigy (Chroma). A channelled sentry that hits every enemy within 20 m
// five times a second with Chroma's element (variant; default Heat)
// (Effigy@2821420).
fn on_cast(a) {
    a.rule("ability.effigy");
    let v = a.variant;
    if v == "" { v = "Heat"; }
    a.channel("");
    a.pulse(#{
        hit: #{ type: v, damage: a.value("Sentry: damage/tick") },
        every: 1.0 / a.raw("Sentry: ticks/second"),
        targets: 1000,
        radius: a.raw("Sentry: attack range"),
        seconds: 1000000,
    });
    a.note("the sentry's status chance is not stated on the wiki: no procs");
    a.note("Chroma's -50% armor while Effigy is out, and the sentry's own health, are not modelled");
}
