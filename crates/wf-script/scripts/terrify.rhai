// Terrify (Nekros; Helminth). Up to 20 enemies (x Strength), nearest first,
// panic: they stop attacking and lose 60% (x Strength) of their armor while
// it lasts (Terrify@2821497).
fn on_cast(a) {
    a.rule("ability.terrify");
    a.rule("ability.mark_strip_largest");
    a.rule("ability.disarm");
    let strip = a.value("armor reduction");
    if strip > 1.0 { strip = 1.0; }
    a.mark(#{
        seconds: a.value("duration"),
        radius: a.value("range"),
        targets: a.value("affected enemies").floor().to_int(),
        disarm: true,
        armor_reduction: strip,
    });
    a.note("panicked enemies fleeing out of range or line of fire is not modelled");
}
