// Hall of Mirrors (Mirage). Holograms repeat the active weapon's hits. At
// rank 3, two holograms fire guns at 40% each and four swing melee at 20%
// each, times Ability Strength (Hall of Mirrors@2836516). The importer
// misreads these values ("5%×1 / 10%×2 / ..."), so they are written here
// from the article.
fn on_cast(a) {
    a.rule("ability.hologram_hits");
    a.clones(#{
        count: 2, share: 0.40 * a.strength,
        melee_count: 4, melee_share: 0.20 * a.strength,
        seconds: a.value("duration"),
    });
    a.note("holograms drawing enemy fire is not modelled");
}
