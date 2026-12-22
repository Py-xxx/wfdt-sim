// Penance (Harrow). Fire rate and reload speed for 4 s plus 1.54 s per
// 100 shields sacrificed, at most 120 s (Penance@2821445).
fn on_cast(a) {
    a.rule("ability.penance");
    let d = a.value("base time") + a.value("bonus per 100 shields") * a.shield / 100.0;
    if d > a.raw("max duration") { d = a.raw("max duration"); }
    a.buff("fire_rate", a.value("fire rate and attack speed bonus"), d);
    a.buff("reload_speed", a.value("reload speed bonus"), d);
    a.note("full shields are taken as sacrificed; losing them, the heal and the lifesteal are not modelled");
}
