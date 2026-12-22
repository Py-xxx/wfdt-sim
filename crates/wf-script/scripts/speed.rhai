// Speed (Volt). Reload speed for its duration (Speed@2821595).
fn on_cast(a) {
    a.rule("ability.speed");
    a.buff("reload_speed", a.value("reload speed buff"), a.value("duration"));
    a.refreshable();
    a.note("movement and melee attack speed are not modelled");
}
