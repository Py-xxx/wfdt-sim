// Ensnare (Khora). Binds a target and pulls in enemies around it, then
// those around them; all are held (Ensnare@2821474). It can't be cast on
// enemies it holds, but is cast again on new ones while it lasts.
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
        recast_unaffected: true,
    });
    a.rule("ability.whipclaw_marks");
    a.rule("ability.pull");
    a.rule("ability.recast_unaffected");
    a.note("held enemies are those within twice the spread radius of the player (target and branch pulls); all are pulled to within 1.5 m of the held enemy nearest the player at 10 m/s");
}
