// Thermal Sunder (Gauss; Helminth at 50% battery). Variant "heat" (default)
// or "cold": the type's damage by battery level, x Strength, with a
// guaranteed proc, to every enemy within the initial radius
// (Thermal Sunder@2829785). The lingering area: ability.thermal_sunder_parts.
fn on_cast(a) {
    a.rule("ability.thermal_sunder");
    a.rule("ability.thermal_sunder_parts");
    let v = a.variant.to_lower();
    if v == "" { v = "heat"; }
    let t = if v == "heat" { "Heat" } else if v == "cold" { "Cold" } else { throw "Thermal Sunder variant is heat or cold" };
    let b = a.battery;
    if a.helminth {
        b = 0.5;
    } else {
        a.rule("realism.gauss_battery");
    }
    let label = t + ": " + t + " damage";
    let lo = a.value(label);
    let damage = lo + (a.upper(label) - lo) * b;
    a.strike(#{ hits: [#{ type: t, damage: damage }], radius: a.value(t + ": initial radius"), procs: true });
}
