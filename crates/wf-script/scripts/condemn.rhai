// Condemn (Harrow). A wave travels forward along the ground and chains the
// enemies it reaches in place (Condemn@2821444): 15-20 m x Range long,
// 2.5 m x Range wide, growing as it goes (`ability.line_wave`).
fn on_cast(a) {
    a.one_handed();
    a.rule("ability.condemn");
    a.rule("ability.disarm");
    a.mark(#{
        seconds: a.value("duration"),
        radius: a.value("range"),
        line_width: 2.5 * a.range,
        immobilize: true,
        disarm: true,
        recast_unaffected: true,
    });
    a.note("shields per chained enemy are not modelled");
}
