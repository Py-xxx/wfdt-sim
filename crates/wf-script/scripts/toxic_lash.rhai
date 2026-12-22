// Toxic Lash (Saryn). An Extra Hit of Toxin on every weapon hit (twice the
// gun value for melee) that forces a Toxin proc, landing twice on spored
// enemies; while it is on, weapon hits burst Spores (Toxic Lash@2833607).
fn on_cast(a) {
    a.rule("ability.toxic_lash");
    a.rule("ability.burst_spreads");
    a.rule("extra_hit.forced_proc");
    a.rule("frame.cast_times");
    a.one_handed();
    a.cast_time(1.0);
    let d = a.value("duration");
    a.extra_hit(#{
        type: "Toxin",
        gun: a.value("added gun damage"),
        melee: a.value("added melee damage"),
        seconds: d,
        forced_proc: true,
        infected_twice: true,
    });
    a.burst(#{ seconds: d });
    a.refreshable();
}
