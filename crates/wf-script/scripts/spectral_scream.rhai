// Spectral Scream (Chroma). Channelled: a stream of Chroma's element
// (variant; default Heat) at enemies in a 10 m cone (Spectral
// Scream@2824228).
fn on_cast(a) {
    a.rule("ability.spectral_scream");
    let v = a.variant;
    if v == "" { v = "Heat"; }
    a.channel("");
    a.pulse(#{
        hit: #{ type: v, damage: a.value("damage") },
        every: 1.0,
        targets: 3,
        radius: a.value("cone length"),
        seconds: 1000000,
        status_chance: 1.0,
    });
    a.note("the cone is modelled as the 3 nearest enemies in range");
}
