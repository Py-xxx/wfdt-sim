// Soul Punch (Nekros; Helminth). One hit of Impact on the nearest enemy in
// cast range (Soul Punch@2828780); the execute below 25% health and the
// projectile's extra hits are left out (ability.soul_punch_execute).
fn on_cast(a) {
    a.one_handed();
    a.rule("ability.soul_punch");
    a.rule("ability.soul_punch_execute");
    a.pulse(#{
        hit: #{ type: "Impact", damage: a.value("initial Impact damage") },
        every: 0.1, targets: 1, radius: a.value("cast range"), seconds: 0.2, count: 1,
    });
}
