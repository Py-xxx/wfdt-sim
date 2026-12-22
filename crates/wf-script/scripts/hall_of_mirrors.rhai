// Hall of Mirrors (Mirage). Holograms repeat the active weapon's hits. At
// rank 3, two holograms fire guns at 40% each and four swing melee at 20%
// each, times Ability Strength (Hall of Mirrors@2836516: "40%×2").
fn on_cast(a) {
    a.rule("ability.hologram_hits");
    a.clones(#{
        count: a.count("ranged weapon damage"), share: a.value("ranged weapon damage"),
        melee_count: a.count("melee weapon damage"), melee_share: a.value("melee weapon damage"),
        seconds: a.value("duration"),
    });
    a.note("holograms drawing enemy fire is not modelled");
}
