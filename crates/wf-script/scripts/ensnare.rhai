// Ensnare (Khora). Binds a target and pulls in enemies around it, then
// those around them; all are held (Ensnare@2821474).
fn on_cast(a) {
    a.rule("ability.ensnare");
    a.rule("ability.disarm");
    a.mark(#{
        seconds: a.value("duration") * a.raw("reduced duration"),
        radius: 2.0 * a.value("spread radius"),
        immobilize: true,
        disarm: true,
        weapon_cast_multiplier: 2.0,
        pull: #{ to: 1.5, speed: 10.0 },
    });
    a.rule("ability.whipclaw_marks");
    a.rule("ability.pull");
    a.note("held enemies are those within twice the spread radius of the player (target and branch pulls); all are pulled to within 1.5 m of the held enemy nearest the player at 10 m/s");
}
