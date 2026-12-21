// Nourish (Grendel). Viral like a mod after the weapon's mods, and more
// energy from every source while active. The article gives the energy
// bonus as 1 + (bonus × Ability Strength), e.g. 1 + 0.6 × Strength for the
// Helminth version: only the part over 1x scales.
fn on_cast(a) {
    a.rule("ability.nourish");
    a.refreshable();
    let d = a.value("buff duration");
    a.buff("element:Viral", a.value("Viral damage buff"), d);
    let m = a.raw("energy multiplier");
    a.energy_multiplier(1.0 + (m - 1.0) * a.strength, d);
    a.note("the retaliation explosion when Grendel takes damage is not simulated");
}
