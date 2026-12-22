// Penance (Harrow). Sacrifices Harrow's shields and overshields for fire
// rate and reload speed lasting 4 s plus 1.54 s per 100 shields, at most
// 120 s (Penance@2821445).
fn on_cast(a) {
    a.rule("ability.penance");
    a.rule("ability.penance_sacrifice");
    let max = a.raw("max duration");
    a.sacrifice(#{ base: a.value("base time"), per_shield: a.value("bonus per 100 shields") / 100.0, max: max });
    a.buff("fire_rate", a.value("fire rate and attack speed bonus"), max);
    a.buff("reload_speed", a.value("reload speed bonus"), max);
    a.note("its heal and lifesteal are not modelled");
}
