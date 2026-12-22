// Electric Shield (Volt). Shots through it gain +50% Electricity and twice
// the critical damage (Electric Shield@2823726).
fn on_cast(a) {
    a.rule("ability.electric_shield");
    let d = a.value("duration");
    a.buff("element:Electricity", a.raw("Electricity Damage"), d);
    a.buff("crit_damage_multiplier", a.raw("Critical Damage"), d);
    a.note("every shot is taken to pass through the shield; its Electricity is added like an element mod");
}
