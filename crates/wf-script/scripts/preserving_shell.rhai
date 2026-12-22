// Preserving Shell (Citrine). Damage reduction that grows with kills and
// decays toward its minimum, for its duration.
fn on_cast(a) {
    a.rule("ability.preserving_shell");
    a.refreshable();
    a.defense(#{
        seconds: a.value("duration"),
        damage_reduction: a.value("initial damage reduction"),
        per_kill: a.value("damage reduction per kill"),
        decay: 0.01,
        floor: a.raw("minimum damage reduction"),
        cap: a.raw("max damage reduction"),
    });
    a.note("decay is 1%/s with no delay after kills; assists are not counted");
}
