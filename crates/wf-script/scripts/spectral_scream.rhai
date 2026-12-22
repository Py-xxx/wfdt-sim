// Spectral Scream (Chroma). Channelled: a stream of Chroma's element
// (variant; default Heat, 100% status) each second at enemies in its cone,
// 10 m x the cube root of Ability Range long; each enemy hit passes it to
// one more within 10 m. Chroma holsters his guns while it is on (Spectral
// Scream@2824228).
fn on_cast(a) {
    a.rule("ability.spectral_scream");
    a.rule("ability.scream_cone");
    let v = a.variant;
    if v == "" { v = "Heat"; }
    a.channel("");
    a.holster();
    a.pulse(#{
        hit: #{ type: v, damage: a.value("damage") },
        every: 1.0,
        targets: 1000,
        radius: a.raw("cone length") * a.range ** (1.0 / 3.0),
        cone: 60.0,
        chain: a.raw("spread range"),
        seconds: 1000000,
        status_chance: 1.0,
    });
}
