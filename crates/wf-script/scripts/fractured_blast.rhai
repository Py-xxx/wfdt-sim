// Fractured Blast (Citrine; Helminth). Impact and Slash, each with its proc,
// to enemies in range. Cast it with mode "once": it leaves nothing lasting.
fn on_cast(a) {
    a.rule("ability.fractured_blast");
    let x = a.value("Impact and Slash damage");
    a.strike(#{
        hits: [#{ type: "Impact", damage: x }, #{ type: "Slash", damage: x }],
        radius: a.value("range"),
        procs: true,
    });
    a.note("health and energy orb drops are not simulated");
}
