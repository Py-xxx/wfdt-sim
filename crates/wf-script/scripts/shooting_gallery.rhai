// Shooting Gallery (Mesa). Adds to base damage mods like Serration.
fn on_cast(a) {
    a.rule("ability.shooting_gallery");
    a.buff("base_damage", a.value("damage bonus"), a.value("duration"));
    a.note("weapon jam on nearby enemies is not simulated");
}
