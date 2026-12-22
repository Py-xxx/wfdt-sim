// Electric Shield (Volt). A 6 m wide wall in front of Volt: gun shots
// through it gain +50% Electricity and twice the critical damage; melee
// attacks do not (Electric Shield@2823726).
fn on_cast(a) {
    a.rule("ability.electric_shield");
    a.rule("ability.wall_placement");
    let d = a.value("duration");
    a.buff("element:Electricity", a.raw("Electricity Damage"), d);
    a.buff("crit_damage_multiplier", a.raw("Critical Damage"), d);
    a.wall(#{ width: 6.0, distance: 2.0 });
    a.note("its Electricity is added like an element mod");
}
