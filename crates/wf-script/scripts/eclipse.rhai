// Eclipse (Mirage; Helminth: lower values). Variant "solar" (default): a
// weapon damage multiplier; "lunar": damage reduction, capped at 90%
// (75% through the Helminth) (Eclipse@2821503).
fn on_cast(a) {
    a.rule("ability.eclipse");
    let d = a.value("duration");
    let v = a.variant.to_lower();
    if v == "" || v == "solar" {
        a.buff("multiplier", a.value("weapon and melee damage bonus"), d);
    } else if v == "lunar" {
        let cap = a.raw("damage reduction cap");
        if a.helminth { cap = 0.75; }
        a.defense(#{ seconds: d, damage_reduction: a.value("damage reduction"), cap: cap });
    } else {
        throw "Eclipse variant is solar or lunar";
    }
    a.refreshable();
}
