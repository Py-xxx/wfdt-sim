// Magnetize (Mag; targeted form). Holds the player's target with 2x damage
// vulnerability (x Strength); a 4 m field around it stores 25% of the bullet
// damage that hits enemies inside and deals the stored total per second as
// Magnetic; if the target dies, it explodes at the end (Magnetize@2821494).
fn on_cast(a) {
    a.cast_time(1.0);
    a.rule("frame.cast_times");
    a.one_handed();
    a.rule("ability.magnetize");
    a.mark(#{
        seconds: a.value("Targeted:"),
        radius: 300,
        targets: 1,
        immobilize: true,
        vulnerability: a.value("Targeted: damage multiplier") - 1.0,
        field: #{
            radius: a.value("Targeted: field radius"),
            absorb: a.value("Targeted: damage absorption"),
            type: "Magnetic",
            edge: 0.5,
            explosion: #{
                type: "Blast",
                damage: a.value("Targeted: Blast explosion base damage"),
                radius: a.value("Targeted: explosion radius"),
                falloff: 0.5,
            },
        },
    });
    a.note("the held (protective) form and the pull on nearby enemies are not modelled");
}
