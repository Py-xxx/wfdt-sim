// Redline (Gauss). Gun fire rate, melee attack speed and reload speed, each
// from its low value at an empty battery to its top at full; the wiki scales
// them with Ability Duration (Redline@2834310). The battery level is the
// build's `battery` (realism.gauss_battery).
fn by_battery(lo, hi, b) {
    lo + (hi - lo) * b
}

fn on_cast(a) {
    a.rule("ability.redline");
    a.rule("ability.redline_parts");
    a.rule("realism.gauss_battery");
    let b = a.battery;
    let d = a.value("duration");
    a.buff("gun_fire_rate", by_battery(a.value("fire rate buff"), a.upper("fire rate buff"), b), d);
    a.buff("attack_speed", by_battery(a.value("attack speed buff"), a.upper("attack speed buff"), b), d);
    a.buff("reload_speed", by_battery(a.value("reload speed buff"), a.upper("reload speed buff"), b), d);
}
