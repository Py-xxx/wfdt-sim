// Mesmer Skin (Revenant). Charges that each stop an enemy attack and give
// 1 s of invulnerability; it lasts until they are spent (Mesmer
// Skin@2821544). Fractional charges round up.
fn on_cast(a) {
    a.rule("ability.mesmer_skin");
    a.defense(#{ blocks: a.value("number of charges").ceiling(), block_invulnerable: 1.0 });
    a.note("reflected damage and the attacker's stun are not modelled");
}
