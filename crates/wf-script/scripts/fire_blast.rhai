// Fire Blast (Ember). Heat to everyone within 25 m with a sure Heat proc,
// and their armor reduced for good by 50% x Strength at no heat, up to
// 100% (Fire Blast@2821422). Its infobox gives 0 energy; the importer reads
// the article's 75. Each cast takes half of Immolation's heat and 2%/s off
// its heat rate (Immolation@2823544).
fn on_cast(a) {
    a.rule("ability.fire_blast");
    a.rule("ability.armor_strip");
    a.heat(#{ rate: -0.02, take: 0.5 });
    let r = a.value("wave radius");
    a.strike(#{ hits: [#{ type: "Heat", damage: a.value("Heat damage") }], radius: r, procs: true });
    // "50-100%": 50% x Strength at no heat, capped at the top of the range.
    let strip = a.value("armor reduction");
    if strip > a.raw_upper("armor reduction") { strip = a.raw_upper("armor reduction"); }
    a.mark(#{ seconds: 0.1, radius: r, armor_strip: strip });
    a.note("Immolation's heat lowering the cost and raising the strip is not modelled: the no-heat values are used");
}
