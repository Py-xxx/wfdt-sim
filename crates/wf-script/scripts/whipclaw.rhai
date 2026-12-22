// Whipclaw (Khora). Each attack of the Whipclaw Exalted weapon is a cast:
// its base damage times Ability Strength and the combo, to every enemy in
// the explosion radius, which caps at 10 m (Whipclaw@2821473).
fn on_cast(a) {
    a.rule("ability.whipclaw_combo");
    let r = a.value("explosion radius");
    if r > 10.0 { r = 10.0; }
    a.weapon_cast("Whipclaw", r);
    a.note("Ensnare's x2 and Strangledome's spread to held enemies are not modelled");
}
