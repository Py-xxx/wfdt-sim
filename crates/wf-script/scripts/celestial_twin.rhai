// Celestial Twin (Wukong). A twin with the player's mods at 0.5x damage, crit
// and status chance whole, that stays until it dies (Celestial Twin@2821610).
// It repeats the player's hits for the share of time a summon attacks
// (ability.twin_hits).
fn on_cast(a) {
    a.rule("ability.celestial_twin");
    a.rule("ability.twin_hits");
    a.clones(#{ count: 1, share: a.raw("damage multiplier"), seconds: 1000000, keep_chances: true, summon: true });
    a.placed();
    a.note("the twin's own weapon choice, targets and death are not modelled; marking a target (3x) is not used");
}
