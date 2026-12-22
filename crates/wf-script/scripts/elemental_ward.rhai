// Elemental Ward (Chroma). Variant = element: Heat (health and a burning
// aura), Toxin (reload speed), Cold (armor) or Electricity (shields).
// Health and armor bonuses are shares of base (Elemental Ward@2821418).
fn on_cast(a) {
    a.rule("ability.elemental_ward");
    let v = a.variant.to_lower();
    if v == "" { v = "cold"; }
    if v == "heat" {
        let d = a.value("Heat:");
        a.defense(#{ seconds: d, health_bonus: a.base_health * a.value("Heat: Health bonus") });
        a.pulse(#{
            hit: #{ type: "Heat", damage: a.value("Heat: Heat damage per second") },
            every: 1.0, targets: 1000, radius: a.raw("Heat: burn radius"), seconds: d,
            status_chance: a.raw("Heat: Heat"),
        });
    } else if v == "toxin" {
        let d = a.value("Toxin:");
        a.buff("reload_speed", a.value("Toxin: Reload Speed bonus"), d);
        a.note("Toxin Ward's holster damage and poison aura are not modelled");
    } else if v == "cold" {
        a.defense(#{ seconds: a.value("Cold:"), armor_bonus: a.base_armor * a.value("Cold: Armor bonus") });
        a.note("Cold Ward's damage reflection is not modelled");
    } else if v == "electricity" {
        a.defense(#{ seconds: a.value("Electricity:") });
        a.note("Electric Ward's shield bonus and arc discharges are not modelled");
    } else {
        throw "Elemental Ward variant is heat, toxin, cold or electricity";
    }
    a.refreshable();
}
