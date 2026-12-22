// Reservoirs (Wisp). One mote per cast: variant "Haste" (default), "Shock"
// or "Vitality". The reservoir stays; the player keeps the mote.
fn on_cast(a) {
    a.rule("ability.reservoirs");
    a.placed();
    let v = if a.variant == "" { "Haste" } else { a.variant };
    if v == "Haste" {
        a.buff("fire_rate", a.value("Haste: fire rate"), 0);
        a.note("Haste: movement and melee attack speed are not simulated");
    } else if v == "Shock" {
        a.pulse(#{
            hit: #{ type: "Electricity", damage: a.value("Shock: Electricity damage") },
            every: a.raw("Shock: Shock cooldown"),
            targets: a.raw("Shock: number of targets"),
            radius: a.value("Shock: Shock range"),
            seconds: 100000,
            status_chance: a.raw("Shock: Electricity status chance"),
        });
    } else if v == "Vitality" {
        a.rule("ability.vitality_mote");
        a.defense(#{
            health_bonus: a.value("Vitality: max health"),
            heal_per_s: a.value("Vitality: /s heal over time"),
        });
    } else {
        throw `Reservoirs has no variant ${v}; use Haste, Shock or Vitality`;
    }
}
