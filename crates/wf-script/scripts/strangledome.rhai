// Strangledome (Khora). Holds up to 26 enemies within the grab radius:
// +100% damage taken and damage split between Impact, Puncture and Slash
// each second (Strangledome@2821476).
fn on_cast(a) {
    a.rule("ability.strangledome");
    a.rule("ability.disarm");
    let s = a.value("duration");
    let r = a.value("grab radius");
    let dps = a.value("strength") / 3.0;
    a.mark(#{
        seconds: s, radius: r, immobilize: true, disarm: true, vulnerability: 1.0,
        weapon_cast_share: 0.5, weapon_cast_immune: true,
        pull: #{ to: a.value("dome radius"), speed: 10.0, on_player: true },
    });
    a.rule("ability.whipclaw_marks");
    a.rule("ability.pull");
    for t in ["Impact", "Puncture", "Slash"] {
        a.pulse(#{ hit: #{ type: t, damage: dps }, every: 1.0, targets: 26, radius: r, seconds: s });
    }
    a.note("grabbed enemies are pulled to the dome (within its radius of the player) at 10 m/s");
}
