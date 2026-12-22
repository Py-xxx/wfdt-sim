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
        pull: #{ to: 1.0, reach: 2.0 * a.value("Targeted: field radius"), speed: a.value("Targeted: magnetic pull") },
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
    a.rule("ability.pull");
    a.note("the held (protective) form is not modelled; the drag range (4/6/7/8 m) is not in the data, taken as twice the field radius (8 m at max rank, scaled by Range); dragged enemies move at 1 m/s x magnetic pull to within 1 m");
}
